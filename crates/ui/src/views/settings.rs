use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use crate::services::instances::{save_setting_bool, save_setting_value};

use gpui::prelude::FluentBuilder;
use gpui::{
    AnimationExt, AnyElement, App, AppContext, Entity, InteractiveElement,
    IntoElement, ParentElement, SharedString, SpringAnimation, SpringConfig,
    StatefulInteractiveElement, Styled, Window, div, px, svg,
};

use crate::components::input::{Checkbox, TextInput};
use crate::components::select::{Select, SelectOption};
use crate::theme::Tokens;

pub const SECTION_COUNT: usize = 15;

#[derive(Clone, Default)]
pub struct EnvVarData {
    pub key: String,
    pub value: String,
}

pub type EnvVarMap = Rc<RefCell<HashMap<u64, EnvVarData>>>;

pub struct SettingsState {
    pub tab: usize,
    pub sections: Vec<bool>,
    pub bools: HashMap<String, bool>,
    pub language: Entity<Select>,
    pub theme: Entity<Select>,
    pub provider: Entity<Select>,
    pub memory_min: Entity<TextInput>,
    pub memory_max: Entity<TextInput>,
    pub console_limit: Entity<TextInput>,
    pub jvm_args: Entity<TextInput>,
    pub env_vars: EnvVarMap,
    pub env_rows: Vec<(u64, Entity<TextInput>, Entity<TextInput>)>,
    pub env_next_id: u64,
    pub saving: bool,
}

impl SettingsState {
    pub fn new(
        bools: HashMap<String, bool>,
        language: Entity<Select>,
        theme: Entity<Select>,
        provider: Entity<Select>,
        memory_min: Entity<TextInput>,
        memory_max: Entity<TextInput>,
        console_limit: Entity<TextInput>,
        jvm_args: Entity<TextInput>,
        env_vars: EnvVarMap,
        env_rows: Vec<(u64, Entity<TextInput>, Entity<TextInput>)>,
        env_next_id: u64,
    ) -> Self {
        Self {
            tab: 0,
            sections: vec![true; SECTION_COUNT],
            bools,
            language,
            theme,
            provider,
            memory_min,
            memory_max,
            console_limit,
            jvm_args,
            env_vars,
            env_rows,
            env_next_id,
            saving: false,
        }
    }

    pub fn persist_env_vars(&self) {
        persist_env_vars(&self.env_vars);
    }

    pub fn flag(&self, key: &str, default: bool) -> bool {
        self.bools.get(key).copied().unwrap_or(default)
    }
}

pub struct SettingsHandlers {
    pub on_close: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_tab: Rc<dyn Fn(usize, &gpui::MouseDownEvent, &mut Window, &mut App)>,
    pub on_section: Rc<dyn Fn(usize, &gpui::MouseDownEvent, &mut Window, &mut App)>,
    pub on_bool: Rc<dyn Fn(&'static str, bool, &mut Window, &mut App)>,
    pub on_ram_step: Rc<dyn Fn(bool, f32, &mut Window, &mut App)>,
    pub on_env_add: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_env_remove: Rc<dyn Fn(u64, &mut Window, &mut App)>,
    pub on_save: Rc<dyn Fn(&mut Window, &mut App)>,
}

pub fn persist_env_vars(env_vars: &EnvVarMap) {
    let mut object = serde_json::Map::new();
    for entry in env_vars.borrow().values() {
        let key = entry.key.trim();
        if !key.is_empty() {
            object.insert(key.to_string(), serde_json::Value::String(entry.value.clone()));
        }
    }
    save_setting_value("env_vars", serde_json::Value::Object(object));
}

pub fn make_env_row(
    cx: &mut App,
    tokens: &Tokens,
    env_vars: &EnvVarMap,
    id: u64,
    key: &str,
    value: &str,
) -> (Entity<TextInput>, Entity<TextInput>) {
    let key_input = {
        let env_vars = env_vars.clone();
        cx.new(|cx| {
            TextInput::new(
                cx,
                tokens.clone(),
                SharedString::from(format!("env-key-{id}")),
                "CLAVE",
                key,
            )
            .small()
            .on_change(move |text, _window, _cx| {
                if let Some(entry) = env_vars.borrow_mut().get_mut(&id) {
                    entry.key = text.to_string();
                }
                persist_env_vars(&env_vars);
            })
        })
    };
    let value_input = {
        let env_vars = env_vars.clone();
        cx.new(|cx| {
            TextInput::new(
                cx,
                tokens.clone(),
                SharedString::from(format!("env-value-{id}")),
                "VALOR",
                value,
            )
            .small()
            .on_change(move |text, _window, _cx| {
                if let Some(entry) = env_vars.borrow_mut().get_mut(&id) {
                    entry.value = text.to_string();
                }
                persist_env_vars(&env_vars);
            })
        })
    };
    (key_input, value_input)
}

pub fn render(
    tokens: &Tokens,
    state: &SettingsState,
    handlers: &SettingsHandlers,
    version: &str,
) -> AnyElement {
    let tabs = ["Launcher", "Minecraft", "Personalizar", "Java"];
    let close = handlers.on_close.clone();

    let root = div()
        .flex()
        .flex_col()
        .size_full()
        .bg(tokens.bg_sidebar)
        .text_color(tokens.text_primary)
        .font(tokens.font(tokens.font_weight_normal))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .px(px(20.0))
                .pt(px(20.0))
                .pb(px(10.0))
                .bg(tokens.bg_sidebar)
                .child(
                    div()
                        .text_size(px(17.6))
                        .font(tokens.font(SpringConfigWeight::SEMIBOLD))
                        .text_color(tokens.text_primary)
                        .child("Ajustes"),
                )
                .child(
                    div()
                        .id("settings-close")
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .text_size(px(16.8))
                        .text_color(tokens.text_muted)
                        .hover(|style| style.text_color(tokens.text_primary))
                        .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| close(window, cx))
                        .child("✕"),
                ),
        )
        .child(
            div()
                .flex()
                .gap(px(4.0))
                .px(px(10.0))
                .bg(tokens.bg_sidebar)
                .border_b_1()
                .border_color(tokens.border)
                .children(tabs.into_iter().enumerate().map(|(index, label)| {
                    let active = state.tab == index;
                    let on_tab = handlers.on_tab.clone();
                    div()
                        .id(("settings-tab", index))
                        .flex()
                        .flex_1()
                        .items_center()
                        .justify_center()
                        .px(px(4.0))
                        .py(px(8.0))
                        .cursor_pointer()
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .text_size(px(12.0))
                        .font(tokens.font(gpui::FontWeight(600.0)))
                        .text_color(if active {
                            tokens.text_primary
                        } else {
                            tokens.text_muted
                        })
                        .border_b_1()
                        .border_color(if active {
                            tokens.accent
                        } else {
                            gpui::hsla(0.0, 0.0, 0.0, 0.0)
                        })
                        .hover(|style| style.text_color(tokens.text_primary))
                        .on_mouse_down(gpui::MouseButton::Left, move |event, window, cx| {
                            on_tab(index, event, window, cx);
                        })
                        .child(label)
                        .into_any_element()
                })),
        );

    let content = div()
        .id("settings-scroll")
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .overflow_y_scroll()
        .child(match state.tab {
            0 => launcher_tab(tokens, state, handlers),
            1 => minecraft_tab(tokens, state, handlers),
            2 => personalize_tab(tokens, state, handlers),
            _ => java_tab(tokens, state, handlers),
        });

    root.child(content)
        .child(
            div()
                .px(px(20.0))
                .py(px(12.0))
                .border_t_1()
                .border_color(tokens.border)
                .child({
                    let on_save = handlers.on_save.clone();
                    let saving = state.saving;
                    div()
                        .id("settings-save")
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
                        .shadow(vec![tokens.shadow_sm.to_box_shadow()])
                        .text_size(px(13.6))
                        .font(tokens.font(gpui::FontWeight(600.0)))
                        .text_color(tokens.text_primary)
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                            cx.stop_propagation()
                        })
                        .when(saving, |this| {
                            this.opacity(0.5).cursor_not_allowed().child("Guardando...")
                        })
                        .when(!saving, |this| {
                            this.cursor_pointer()
                                .hover(|style| style.bg(tokens.bg_item_active))
                                .on_mouse_down(
                                    gpui::MouseButton::Left,
                                    move |_event, window, cx| on_save(window, cx),
                                )
                                .child("Guardar Ajustes")
                        })
                }),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .py(px(15.0))
                .px(px(20.0))
                .border_t_1()
                .border_color(tokens.border)
                .bg(tokens.bg_main)
                .child(
                    div()
                        .text_size(px(10.0))
                        .font(tokens.font(gpui::FontWeight(500.0)))
                        .text_color(tokens.text_muted)
                        .child(format!("CubicLauncher v{version}")),
                ),
        )
        .into_any_element()
}

struct SpringConfigWeight;
impl SpringConfigWeight {
    const SEMIBOLD: gpui::FontWeight = gpui::FontWeight::SEMIBOLD;
}

fn accordion(
    tokens: &Tokens,
    index: usize,
    icon: &'static str,
    title: &'static str,
    open: bool,
    handlers: &SettingsHandlers,
    content_height: f32,
    content: AnyElement,
) -> AnyElement {
    let on_section = handlers.on_section.clone();
    let full_height = content_height + 60.0;
    let body = div()
        .flex()
        .flex_col()
        .w_full()
        .flex_shrink_0()
        .overflow_hidden()
        .child(
            div()
                .flex()
                .flex_col()
                .flex_shrink_0()
                .px(px(10.0))
                .pt(px(4.0))
                .pb(px(10.0))
                .child(content),
        )
        .with_spring(
            ("settings-section-height", index),
            SpringAnimation::new(SpringConfig::new(560.0, 47.0, 1.0))
                .to(if open { full_height } else { 0.0 })
                .from(if open { full_height } else { 0.0 }),
            move |this, height| this.max_h(px(height.clamp(0.0, full_height))),
        )
        .into_any_element();

    div()
        .flex()
        .flex_col()
        .w_full()
        .flex_shrink_0()
        .bg(tokens.bg_card)
        .border_b_1()
        .border_color(tokens.border)
        .child(
            div()
                .id(("settings-section", index))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_between()
                .w_full()
                .px(px(10.0))
                .py(px(8.0))
                .rounded(tokens.radius_sm)
                .cursor_pointer()
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .hover(|style| style.bg(tokens.surface_selected))
                .when(open, |this| {
                    this.border_b_1().border_color(tokens.border)
                })
                .on_mouse_down(gpui::MouseButton::Left, move |event, window, cx| {
                    on_section(index, event, window, cx);
                })
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(7.0))
                        .flex_1()
                        .min_w(px(0.0))
                        .child(
                            svg()
                                .path(icon.to_string())
                                .size(px(18.0))
                                .text_color(tokens.text_secondary),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .font(tokens.font(tokens.font_weight_bold))
                                .text_color(tokens.text_primary)
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .text_ellipsis()
                                .child(title),
                        ),
                )
                .child(
                    svg()
                        .path(if open {
                            "icons/ui/chevron-down.svg"
                        } else {
                            "icons/ui/chevron-right.svg"
                        })
                        .size(px(16.0))
                        .text_color(tokens.accent),
                ),
        )
        .child(body)
        .into_any_element()
}

fn section_group(tokens: &Tokens, children: Vec<AnyElement>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .w_full()
        .flex_shrink_0()
        .mb(px(16.0))
        .border_1()
        .border_color(tokens.border)
        .overflow_hidden()
        .children(children)
        .into_any_element()
}

fn checkbox_row(
    tokens: &Tokens,
    state: &SettingsState,
    handlers: &SettingsHandlers,
    key: &'static str,
    label: &'static str,
    default: bool,
) -> AnyElement {
    let checked = state.flag(key, default);
    let on_bool = handlers.on_bool.clone();
    div()
        .flex_shrink_0()
        .py(px(6.0))
        .child(
            Checkbox::new(SharedString::from(format!("settings-check-{key}")), checked)
                .label(label)
                .on_toggle(move |value, window, cx| on_bool(key, value, window, cx))
                .render(tokens),
        )
        .into_any_element()
}

fn text_field(tokens: &Tokens, label: &'static str, value: &str) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .mb(px(10.0))
        .flex_shrink_0()
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .text_size(px(11.2))
                .text_color(tokens.text_secondary)
                .child(label),
        )
        .child(
            div()
                .w_full()
                .px(px(12.0))
                .py(px(10.0))
                .rounded(tokens.radius_sm)
                .border_1()
                .border_color(tokens.border)
                .bg(tokens.bg_input)
                .text_size(px(12.0))
                .text_color(tokens.text_primary)
                .child(value.to_string()),
        )
        .into_any_element()
}

fn select_control(entity: Entity<Select>) -> AnyElement {
    div()
        .w_full()
        .mb(px(10.0))
        .flex_shrink_0()
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(entity)
        .into_any_element()
}

fn ram_selector(
    tokens: &Tokens,
    state: &SettingsState,
    handlers: &SettingsHandlers,
) -> AnyElement {
    let stepper = |is_max: bool, entity: Entity<TextInput>| {
        let minus = handlers.on_ram_step.clone();
        let plus = handlers.on_ram_step.clone();
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .mb(px(12.0))
            .flex_shrink_0()
            .child(
                div()
                    .text_size(px(11.2))
                    .text_color(tokens.text_secondary)
                    .child(if is_max {
                        "Máxima (GB)"
                    } else {
                        "Mínima (GB)"
                    }),
            )
            .child(
                div()
                    .id(("ram-stepper", usize::from(is_max)))
                    .flex()
                    .items_center()
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .rounded(tokens.radius_sm)
                    .border_1()
                    .border_color(tokens.border)
                    .bg(tokens.bg_input)
                    .shadow(vec![tokens.shadow_inset.to_box_shadow()])
                    .child(
                        div()
                            .id(("ram-minus", usize::from(is_max)))
                            .px(px(14.0))
                            .py(px(8.0))
                            .text_size(px(15.4))
                            .font(tokens.font(gpui::FontWeight(700.0)))
                            .text_color(tokens.text_secondary)
                            .cursor_pointer()
                            .hover(|style| style.text_color(tokens.text_primary))
                            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                                cx.stop_propagation()
                            })
                            .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                                minus(is_max, -0.5, window, cx);
                            })
                            .child("−"),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .child(entity),
                    )
                    .child(
                        div()
                            .id(("ram-plus", usize::from(is_max)))
                            .px(px(14.0))
                            .py(px(8.0))
                            .text_size(px(15.4))
                            .font(tokens.font(gpui::FontWeight(700.0)))
                            .text_color(tokens.text_secondary)
                            .cursor_pointer()
                            .hover(|style| style.text_color(tokens.text_primary))
                            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                                cx.stop_propagation()
                            })
                            .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                                plus(is_max, 0.5, window, cx);
                            })
                            .child("+"),
                    ),
            )
            .into_any_element()
    };
    div()
        .flex()
        .flex_col()
        .child(stepper(false, state.memory_min.clone()))
        .child(stepper(true, state.memory_max.clone()))
        .child(hint(
            tokens,
            "La memoria mínima es lo que Java reserva al inicio, la máxima es el límite que puede usar.",
        ))
        .into_any_element()
}

fn select_field(tokens: &Tokens, label: &'static str, value: &str) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .mb(px(10.0))
        .flex_shrink_0()
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .text_size(px(11.2))
                .font(tokens.font(tokens.font_weight_medium))
                .text_color(tokens.text_secondary)
                .child(label),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .w_full()
                .px(px(12.0))
                .py(px(10.0))
                .rounded(tokens.radius_sm)
                .border_1()
                .border_color(tokens.border)
                .bg(tokens.surface_active)
                .text_size(px(12.0))
                .text_color(tokens.text_primary)
                .child(value.to_string())
                .child(
                    svg()
                        .path("icons/ui/chevron-down.svg")
                        .size(px(16.0))
                        .text_color(tokens.text_secondary),
                ),
        )
        .into_any_element()
}

fn hint(tokens: &Tokens, text: &str) -> AnyElement {
    div()
        .flex_shrink_0()
        .mt(px(6.0))
        .text_size(px(10.5))
        .text_color(tokens.text_muted)
        .child(text.to_string())
        .into_any_element()
}

fn launcher_tab(tokens: &Tokens, state: &SettingsState, handlers: &SettingsHandlers) -> AnyElement {
    section_group(
        tokens,
        vec![
            accordion(
                tokens,
                0,
                "icons/nav/sliders.svg",
                "General",
                state.sections[0],
                handlers,
                157.0,
                div()
                    .flex()
                    .flex_col()
                    .child(select_control(state.language.clone()))
                    .child(checkbox_row(tokens, state, handlers, "discord_presence", "Presencia de Discord", true))
                    .child(checkbox_row(tokens, state, handlers, "hide_on_launch", "Ocultar el launcher al jugar", false))
                    .child(checkbox_row(tokens, state, handlers, "open_console_on_launch", "Abrir la consola al iniciar instancias", false))
                    .into_any_element(),
            ),
            accordion(
                tokens,
                1,
                "icons/instance/database.svg",
                "Almacenamiento",
                state.sections[1],
                handlers,
                95.0,
                div()
                    .flex()
                    .flex_col()
                    .child(text_field(tokens, "Ubicación actual", "~/.cubic/instances"))
                    .child(hint(tokens, "Elige dónde guardar tus instancias. Puedes cambiar la carpeta cuando quieras."))
                    .into_any_element(),
            ),
            accordion(
                tokens,
                2,
                "icons/nav/pencil.svg",
                "Temas",
                state.sections[2],
                handlers,
                95.0,
                div()
                    .flex()
                    .flex_col()
                    .child(select_control(state.theme.clone()))
                    .child(hint(tokens, "Los temas personalizados se aplican en tiempo real."))
                    .into_any_element(),
            ),
            accordion(
                tokens,
                4,
                "icons/ui/download.svg",
                "Actualizaciones",
                state.sections[4],
                handlers,
                58.0,
                div()
                    .flex()
                    .flex_col()
                    .child(checkbox_row(tokens, state, handlers, "auto_updates", "Buscar actualizaciones al iniciar", true))
                    .child(hint(tokens, "Mantén el launcher actualizado para recibir las últimas mejoras."))
                    .into_any_element(),
            ),
            accordion(
                tokens,
                5,
                "icons/brand/cubic.svg",
                "Sobre Nosotros",
                state.sections[5],
                handlers,
                220.0,
                about_content(tokens),
            ),
        ],
    )
}

fn open_url(url: &'static str) {
    std::thread::spawn(move || {
        if let Err(error) = open::that(url) {
            eprintln!("No se pudo abrir {url}: {error}");
        }
    });
}

fn about_content(tokens: &Tokens) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .items_center()
        .gap(px(14.0))
        .py(px(8.0))
        .px(px(4.0))
        .text_center()
        .child(
            div()
                .max_w(px(280.0))
                .text_size(px(11.2))
                .text_color(tokens.text_secondary)
                .child("CubicLauncher es un lanzador de código abierto, libre y hecho por voluntarios."),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(14.0))
                .child(
                    div()
                        .id("about-discord")
                        .cursor_pointer()
                        .opacity(0.5)
                        .hover(|style| style.opacity(0.8))
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, _| {
                            open_url("https://discord.gg/XQrRFWRyp");
                        })
                        .child(
                            svg()
                                .path("icons/brand/discord.svg")
                                .size(px(20.0))
                                .text_color(tokens.text_primary),
                        ),
                )
                .child(
                    div()
                        .id("about-github")
                        .cursor_pointer()
                        .opacity(0.5)
                        .hover(|style| style.opacity(0.8))
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, _| {
                            open_url("https://github.com/CubicLauncherDevs/CubicLauncher");
                        })
                        .child(
                            svg()
                                .path("icons/brand/github.svg")
                                .size(px(20.0))
                                .text_color(tokens.text_primary),
                        ),
                )
                .child(
                    div()
                        .id("about-issue")
                        .cursor_pointer()
                        .opacity(0.5)
                        .hover(|style| style.opacity(0.8))
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, _| {
                            open_url("https://github.com/CubicLauncherDevs/CubicLauncher/issues");
                        })
                        .child(
                            svg()
                                .path("icons/ui/flag.svg")
                                .size(px(20.0))
                                .text_color(tokens.text_primary),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .text_size(px(10.4))
                .text_color(tokens.text_muted)
                .opacity(0.7)
                .child("hecho por")
                .child(
                    div()
                        .id("about-notstaff")
                        .text_color(tokens.accent)
                        .cursor_pointer()
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, _| {
                            open_url("https://github.com/staff6773");
                        })
                        .hover(|style| style.opacity(0.8))
                        .child("Notstaff"),
                )
                .child("y")
                .child(
                    div()
                        .id("about-santi")
                        .text_color(tokens.accent)
                        .cursor_pointer()
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, _| {
                            open_url("https://github.com/santiagolxx");
                        })
                        .hover(|style| style.opacity(0.8))
                        .child("Santiagolxx"),
                )
                .child("(mitkomm)"),
        )
        .child(
            div()
                .max_w(px(280.0))
                .text_size(px(10.4))
                .text_color(tokens.text_muted)
                .child("Si distribuís una versión modificada, incluí un enlace a este repositorio y el crédito a CubicLauncher."),
        )
        .into_any_element()
}

fn minecraft_tab(tokens: &Tokens, state: &SettingsState, handlers: &SettingsHandlers) -> AnyElement {
    section_group(
        tokens,
        vec![
            accordion(
                tokens,
                6,
                "icons/instance/database.svg",
                "Rendimiento (RAM)",
                state.sections[6],
                handlers,
                330.0,
                ram_selector(tokens, state, handlers),
            ),
            accordion(
                tokens,
                7,
                "icons/instance/check-square.svg",
                "Opciones de Minecraft",
                state.sections[7],
                handlers,
                90.0,
                div()
                    .flex()
                    .flex_col()
                    .child(checkbox_row(tokens, state, handlers, "show_snapshots", "Mostrar versiones Snapshots", false))
                    .child(checkbox_row(tokens, state, handlers, "show_alpha", "Mostrar versiones Alpha", false))
                    .child(checkbox_row(tokens, state, handlers, "show_unstable_loaders", "Mostrar versiones inestables de los loaders", false))
                    .into_any_element(),
            ),
            accordion(
                tokens,
                8,
                "icons/ui/download.svg",
                "Proveedor de descargas",
                state.sections[8],
                handlers,
                67.0,
                div()
                    .flex()
                    .flex_col()
                    .child(select_control(state.provider.clone()))
                    .into_any_element(),
            ),
            accordion(
                tokens,
                9,
                "icons/instance/terminal.svg",
                "Opciones de Consola",
                state.sections[9],
                handlers,
                220.0,
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .mb(px(12.0))
                            .flex_shrink_0()
                            .child(
                                div()
                                    .text_size(px(12.8))
                                    .text_color(tokens.text_secondary)
                                    .child("Límite del historial"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .max_w(px(180.0))
                                    .w_full()
                                    .px(px(10.0))
                                    .py(px(6.0))
                                    .rounded(tokens.radius_sm)
                                    .border_1()
                                    .border_color(tokens.border)
                                    .bg(tokens.bg_input)
                                    .shadow(vec![tokens.shadow_inset.to_box_shadow()])
                                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation()
                                    })
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .child(state.console_limit.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(13.6))
                                            .font(tokens.font(gpui::FontWeight(600.0)))
                                            .text_color(tokens.text_muted)
                                            .child("/"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(13.6))
                                            .font(tokens.font(gpui::FontWeight(600.0)))
                                            .text_color(tokens.text_muted)
                                            .child("5000"),
                                    ),
                            ),
                    )
                    .child(checkbox_row(tokens, state, handlers, "console_show_level_tags", "Mostrar etiquetas de nivel", true))
                    .child(hint(tokens, "Máximo de líneas que se conservarán en la consola de cada instancia (100-5000)."))
                    .into_any_element(),
            ),
            accordion(
                tokens,
                10,
                "icons/instance/check-square.svg",
                "Perfiles de opciones",
                state.sections[10],
                handlers,
                20.0,
                div()
                    .text_size(px(11.2))
                    .text_color(tokens.text_secondary)
                    .child("Perfiles globales de options.txt para aplicar a las instancias.")
                    .into_any_element(),
            ),
        ],
    )
}

fn personalize_tab(
    tokens: &Tokens,
    state: &SettingsState,
    handlers: &SettingsHandlers,
) -> AnyElement {
    section_group(
        tokens,
        vec![
            accordion(
                tokens,
                11,
                "icons/ui/interface.svg",
                "Interfaz",
                state.sections[11],
                handlers,
                201.0,
                div()
                    .flex()
                    .flex_col()
                    .child(select_field(tokens, "Escala de interfaz", "100 %"))
                    .child(select_field(tokens, "Densidad", "Del tema"))
                    .child(select_field(tokens, "Fuente", "Del tema"))
                    .into_any_element(),
            ),
            accordion(
                tokens,
                12,
                "icons/ui/bell.svg",
                "Notificaciones",
                state.sections[12],
                handlers,
                58.0,
                div()
                    .flex()
                    .flex_col()
                    .child(checkbox_row(tokens, state, handlers, "prominent_notifications", "Notificaciones destacadas", false))
                    .child(hint(tokens, "Avisos grandes y centrados, con títulos en mayúsculas y mensajes fáciles de leer."))
                    .into_any_element(),
            ),
        ],
    )
}

fn advanced_content(
    tokens: &Tokens,
    state: &SettingsState,
    handlers: &SettingsHandlers,
) -> AnyElement {
    let mut env_section = div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .child(
            div()
                .mb(px(8.0))
                .text_size(px(11.2))
                .text_color(tokens.text_secondary)
                .child("Variables de Entorno"),
        );
    for (id, key_input, value_input) in state.env_rows.iter() {
        let id = *id;
        let on_remove = handlers.on_env_remove.clone();
        let field = |entity: Entity<TextInput>| {
            div()
                .flex()
                .items_center()
                .flex_1()
                .min_w(px(0.0))
                .h(px(28.0))
                .px(px(8.0))
                .rounded(tokens.radius_sm)
                .border_1()
                .border_color(tokens.border)
                .bg(tokens.bg_input)
                .shadow(vec![tokens.shadow_inset.to_box_shadow()])
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(entity)
                .into_any_element()
        };
        env_section = env_section.child(
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .mb(px(4.0))
                .flex_shrink_0()
                .child(field(key_input.clone()))
                .child(
                    div()
                        .flex_shrink_0()
                        .text_size(px(11.2))
                        .text_color(tokens.text_muted)
                        .child("="),
                )
                .child(field(value_input.clone()))
                .child(
                    div()
                        .id(("env-remove", id as usize))
                        .flex_shrink_0()
                        .px(px(2.0))
                        .text_size(px(14.0))
                        .text_color(tokens.text_muted)
                        .cursor_pointer()
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .hover(|style| style.text_color(tokens.error))
                        .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| on_remove(id, window, cx))
                        .child("✕"),
                ),
        );
    }
    let on_add = handlers.on_env_add.clone();
    env_section = env_section.child(
        div()
            .id("env-add")
            .mt(px(2.0))
            .px(px(10.0))
            .py(px(4.0))
            .rounded(tokens.radius_sm)
            .border_1()
            .border_dashed()
            .border_color(tokens.border)
            .text_size(px(11.2))
            .text_color(tokens.text_secondary)
            .cursor_pointer()
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .hover(|style| {
                style
                    .border_color(tokens.text_muted)
                    .text_color(tokens.text_primary)
            })
            .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| on_add(window, cx))
            .child("+ Añadir"),
    );

    div()
        .flex()
        .flex_col()
        .child(
            div()
                .mb(px(6.0))
                .text_size(px(11.2))
                .text_color(tokens.text_secondary)
                .child("Argumentos JVM"),
        )
        .child(
            div()
                .w_full()
                .min_h(px(60.0))
                .px(px(10.0))
                .py(px(8.0))
                .mb(px(12.0))
                .rounded(tokens.radius_sm)
                .border_1()
                .border_color(tokens.border)
                .bg(tokens.bg_input)
                .shadow(vec![tokens.shadow_inset.to_box_shadow()])
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .w_full()
                        .child(state.jvm_args.clone()),
                ),
        )
        .child(env_section)
        .into_any_element()
}

fn java_tab(tokens: &Tokens, state: &SettingsState, handlers: &SettingsHandlers) -> AnyElement {
    let runtime_card = |major: u8| {
        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap(px(6.0))
            .p(px(10.0))
            .mb(px(8.0))
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .rounded(tokens.radius_sm)
            .border_1()
            .border_color(tokens.border)
            .bg(tokens.bg_input)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font(tokens.font(gpui::FontWeight(600.0)))
                            .text_color(tokens.text_primary)
                            .child(format!("Java {major}")),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(tokens.text_muted)
                            .child("No instalado"),
                    ),
            )
            .child(
                div()
                    .text_size(px(10.5))
                    .text_color(tokens.text_secondary)
                    .child(format!("Ruta de Java {major}")),
            )
            .into_any_element()
    };

    section_group(
        tokens,
        vec![
            accordion(
                tokens,
                13,
                "icons/instance/terminal.svg",
                "Entornos Java (Runtimes)",
                state.sections[13],
                handlers,
                420.0,
                div()
                    .flex()
                    .flex_col()
                    .child(runtime_card(8))
                    .child(runtime_card(17))
                    .child(runtime_card(21))
                    .child(runtime_card(25))
                    .child(
                        div()
                            .mt(px(4.0))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .px(px(12.0))
                            .py(px(6.0))
                            .rounded(tokens.radius_sm)
                            .border_1()
                            .border_color(tokens.border)
                            .bg(tokens.bg_input)
                            .text_size(px(11.2))
                            .font(tokens.font(gpui::FontWeight(600.0)))
                            .text_color(tokens.text_secondary)
                            .cursor_pointer()
                            .hover(|style| style.text_color(tokens.text_primary))
                            .child("Detectar Rutas"),
                    )
                    .into_any_element(),
            ),
            accordion(
                tokens,
                14,
                "icons/nav/settings.svg",
                "Avanzado",
                state.sections[14],
                handlers,
                360.0,
                advanced_content(tokens, state, handlers),
            ),
        ],
    )
}

pub struct SettingsView {
    tokens: Tokens,
    state: SettingsState,
    version: String,
    on_close: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
}

impl SettingsView {
    pub fn new(
        cx: &mut gpui::Context<Self>,
        tokens: Tokens,
        version: String,
        doc: &serde_json::Value,
        bools: HashMap<String, bool>,
    ) -> Self {
        let get_str = |key: &str, default: &str| {
            doc.get(key)
                .and_then(serde_json::Value::as_str)
                .unwrap_or(default)
                .to_string()
        };
        let min_gb = doc
            .get("min_memory")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(1024) as f32
            / 1024.0;
        let max_gb = doc
            .get("max_memory")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(2048) as f32
            / 1024.0;
        let console_limit = doc
            .get("console_history_limit")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(3000);

        let language_value = get_str("language", "es");
        let language = cx.new(|cx| {
            Select::new(
                cx,
                tokens.clone(),
                "settings-language",
                language_value,
                vec![
                    SelectOption::new("es", "Español"),
                    SelectOption::new("en", "English"),
                ],
            )
            .label("Idioma")
            .on_change(|value, _window, _cx| {
                save_setting_value("language", serde_json::Value::String(value.to_string()));
            })
        });
        let theme_value = get_str("theme", "dark");
        let theme = cx.new(|cx| {
            Select::new(
                cx,
                tokens.clone(),
                "settings-theme",
                theme_value,
                vec![
                    SelectOption::new("dark", "Oscuro"),
                    SelectOption::new("light", "Claro"),
                    SelectOption::new("lima", "Lima"),
                    SelectOption::new("navidad", "Navidad"),
                ],
            )
            .label("Tema")
            .on_change(|value, _window, _cx| {
                save_setting_value("theme", serde_json::Value::String(value.to_string()));
            })
        });
        let provider_value = get_str("download_provider", "official");
        let provider = cx.new(|cx| {
            Select::new(
                cx,
                tokens.clone(),
                "settings-download-provider",
                provider_value,
                vec![
                    SelectOption::new("official", "Oficial (Mojang)").subtitle(
                        "Servidores oficiales. Recomendado fuera de China.",
                    ),
                    SelectOption::new("bmclapi", "BMCLAPI (China)").subtitle(
                        "Espejo para jugadores en China con descargas lentas.",
                    ),
                ],
            )
            .label("Servidor de descargas")
            .compact(true)
            .on_change(|value, _window, _cx| {
                save_setting_value(
                    "download_provider",
                    serde_json::Value::String(value.to_string()),
                );
            })
        });
        let memory_min = cx.new(|cx| {
            TextInput::new(
                cx,
                tokens.clone(),
                "settings-memory-min",
                "1",
                format!("{min_gb}"),
            )
            .bare()
            .align_center()
            .on_change(|value, _window, _cx| {
                if let Ok(gb) = value.trim().parse::<f32>()
                    && gb > 0.0
                {
                    save_setting_value(
                        "min_memory",
                        serde_json::json!((gb.clamp(0.5, 64.0) * 1024.0).round() as u32),
                    );
                }
            })
        });
        let memory_max = cx.new(|cx| {
            TextInput::new(
                cx,
                tokens.clone(),
                "settings-memory-max",
                "2",
                format!("{max_gb}"),
            )
            .bare()
            .align_center()
            .on_change(|value, _window, _cx| {
                if let Ok(gb) = value.trim().parse::<f32>()
                    && gb > 0.0
                {
                    save_setting_value(
                        "max_memory",
                        serde_json::json!((gb.clamp(0.5, 64.0) * 1024.0).round() as u32),
                    );
                }
            })
        });
        let console_limit_input = cx.new(|cx| {
            TextInput::new(
                cx,
                tokens.clone(),
                "settings-console-limit",
                "3000",
                format!("{console_limit}"),
            )
            .bare()
            .align_right()
            .on_change(|value, _window, _cx| {
                if let Ok(lines) = value.trim().parse::<u32>() {
                    save_setting_value(
                        "console_history_limit",
                        serde_json::json!(lines.clamp(100, 5000)),
                    );
                }
            })
        });
        let jvm_args_value = get_str("jvm_args", "");
        let jvm_args = cx.new(|cx| {
            TextInput::new(
                cx,
                tokens.clone(),
                "settings-jvm-args",
                "-Xmx2G -Xms1G ...",
                jvm_args_value,
            )
            .small()
            .on_change(|value, _window, _cx| {
                save_setting_value("jvm_args", serde_json::Value::String(value.to_string()));
            })
        });
        let env_map: EnvVarMap = Rc::new(RefCell::new(HashMap::new()));
        if let Some(object) = doc.get("env_vars").and_then(serde_json::Value::as_object) {
            for (index, (key, value)) in object.iter().enumerate() {
                env_map.borrow_mut().insert(
                    index as u64,
                    EnvVarData {
                        key: key.clone(),
                        value: value.as_str().unwrap_or("").to_string(),
                    },
                );
            }
        }
        if env_map.borrow().is_empty() {
            env_map.borrow_mut().insert(0, EnvVarData::default());
        }
        let mut entries: Vec<(u64, String, String)> = env_map
            .borrow()
            .iter()
            .map(|(id, entry)| (*id, entry.key.clone(), entry.value.clone()))
            .collect();
        entries.sort_by_key(|(id, _, _)| *id);
        let mut env_rows = Vec::new();
        for (id, key, value) in entries {
            let (key_input, value_input) = make_env_row(cx, &tokens, &env_map, id, &key, &value);
            env_rows.push((id, key_input, value_input));
        }
        let env_next_id = env_rows
            .iter()
            .map(|(id, _, _)| *id)
            .max()
            .map(|id| id + 1)
            .unwrap_or(0);

        let state = SettingsState::new(
            bools,
            language,
            theme,
            provider,
            memory_min,
            memory_max,
            console_limit_input,
            jvm_args,
            env_map,
            env_rows,
            env_next_id,
        );
        Self {
            tokens,
            state,
            version,
            on_close: None,
        }
    }

    pub fn set_on_close(&mut self, handler: Rc<dyn Fn(&mut Window, &mut App)>) {
        self.on_close = Some(handler);
    }
}

impl gpui::Render for SettingsView {
    fn render(
        &mut self,
        _window: &mut Window,
        cx: &mut gpui::Context<Self>,
    ) -> impl IntoElement {
        let entity = cx.entity();
        let on_close = self
            .on_close
            .clone()
            .unwrap_or_else(|| Rc::new(|_window: &mut Window, _cx: &mut App| {}));
        let handlers = SettingsHandlers {
            on_close,
            on_tab: {
                let entity = entity.clone();
                Rc::new(move |index, _event, _window, cx| {
                    entity.update(cx, |view, cx| {
                        view.state.tab = index;
                        cx.notify();
                    });
                })
            },
            on_section: {
                let entity = entity.clone();
                Rc::new(move |index, _event, _window, cx| {
                    entity.update(cx, |view, cx| {
                        if let Some(open) = view.state.sections.get_mut(index) {
                            *open = !*open;
                            cx.notify();
                        }
                    });
                })
            },
            on_bool: {
                let entity = entity.clone();
                Rc::new(move |key, value, _window, cx| {
                    save_setting_bool(key, value);
                    entity.update(cx, |view, cx| {
                        view.state.bools.insert(key.to_string(), value);
                        cx.notify();
                    });
                })
            },
            on_ram_step: {
                let entity = entity.clone();
                Rc::new(move |is_max, delta, _window, cx| {
                    entity.update(cx, |view, cx| {
                        let (input, key, default) = if is_max {
                            (view.state.memory_max.clone(), "max_memory", 2.0f32)
                        } else {
                            (view.state.memory_min.clone(), "min_memory", 1.0f32)
                        };
                        let current = input
                            .read(cx)
                            .value()
                            .trim()
                            .parse::<f32>()
                            .unwrap_or(default);
                        let next = (((current + delta).clamp(0.5, 64.0)) * 2.0).round() / 2.0;
                        save_setting_value(
                            key,
                            serde_json::json!((next * 1024.0).round() as u32),
                        );
                        input.update(cx, |input, cx| {
                            input.set_value(format!("{next}"), cx);
                        });
                        cx.notify();
                    });
                })
            },
            on_env_add: {
                let entity = entity.clone();
                Rc::new(move |_window, cx| {
                    entity.update(cx, |view, cx| {
                        let id = view.state.env_next_id;
                        view.state.env_next_id += 1;
                        view.state
                            .env_vars
                            .borrow_mut()
                            .insert(id, EnvVarData::default());
                        let shared = view.state.env_vars.clone();
                        let tokens = view.tokens.clone();
                        let (key, value) = make_env_row(cx, &tokens, &shared, id, "", "");
                        view.state.env_rows.push((id, key, value));
                        cx.notify();
                    });
                })
            },
            on_env_remove: {
                let entity = entity.clone();
                Rc::new(move |id, _window, cx| {
                    entity.update(cx, |view, cx| {
                        view.state.env_vars.borrow_mut().remove(&id);
                        view.state.env_rows.retain(|(row_id, _, _)| *row_id != id);
                        view.state.persist_env_vars();
                        cx.notify();
                    });
                })
            },
            on_save: {
                let entity = entity.clone();
                Rc::new(move |_window, cx| {
                    entity.update(cx, |view, cx| {
                        view.state.saving = true;
                        cx.notify();
                    });
                    let entity = entity.clone();
                    cx.spawn(async move |cx| {
                        cx.background_executor()
                            .timer(Duration::from_millis(1000))
                            .await;
                        entity
                            .update(cx, |view, cx| {
                                if view.state.saving {
                                    view.state.saving = false;
                                    cx.notify();
                                }
                            })
                            .ok();
                    })
                    .detach();
                })
            },
        };
        render(&self.tokens, &self.state, &handlers, &self.version)
    }
}
