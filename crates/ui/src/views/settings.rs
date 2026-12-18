use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use crate::services::instances::{save_setting_bool, save_setting_value};
use crate::services::java::{
    self, DEFAULT_JRE_VENDORS, JRE_VERSIONS, JreInfo, vendor_hint, vendor_label,
};
use crate::services::tasks;

use gpui::prelude::FluentBuilder;
use gpui::{
    Animation, AnimationExt, AnyElement, App, AppContext, Entity, InteractiveElement, IntoElement,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, div, percentage, px,
    relative, svg,
};

use crate::components::Collapsible;
use crate::components::input::{Checkbox, Slider, Switch, TextInput};
use crate::components::select::{Select, SelectOption};
use crate::components::textarea::TextArea;
use crate::services::notifications::{self, NotificationPreferences};
use crate::theme::Tokens;

pub const SECTION_COUNT: usize = 15;

#[derive(Clone, Default)]
pub struct EnvVarData {
    pub key: String,
    pub value: String,
}

pub type EnvVarMap = Rc<RefCell<HashMap<u64, EnvVarData>>>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum JreAction {
    Installing,
    Uninstalling,
}

#[derive(Clone, Debug)]
pub enum NotificationPrefChange {
    Enabled(bool),
    Position(String),
    Size(String),
    UppercaseTitle(bool),
    BoldTitle(bool),
    TitleSize(f32),
    MessageSize(f32),
    DurationSeconds(f32),
    Reset,
}

fn apply_notification_change(
    preferences: &Rc<RefCell<NotificationPreferences>>,
    change: NotificationPrefChange,
    cx: &mut App,
) {
    let mut prefs = preferences.borrow_mut();
    match change {
        NotificationPrefChange::Enabled(value) => prefs.enabled = value,
        NotificationPrefChange::Position(value) => prefs.position = value,
        NotificationPrefChange::Size(value) => prefs.size = value,
        NotificationPrefChange::UppercaseTitle(value) => prefs.uppercase_title = value,
        NotificationPrefChange::BoldTitle(value) => prefs.bold_title = value,
        NotificationPrefChange::TitleSize(value) => prefs.title_size = value,
        NotificationPrefChange::MessageSize(value) => prefs.message_size = value,
        NotificationPrefChange::DurationSeconds(value) => prefs.duration_seconds = value,
        NotificationPrefChange::Reset => {
            *prefs = NotificationPreferences::default();
            notifications::reset_preferences();
            drop(prefs);
            cx.refresh_windows();
            return;
        }
    }
    notifications::save_preferences(&prefs);
    drop(prefs);
    cx.refresh_windows();
}

pub struct JreCardState {
    pub version: u8,
    pub path: Entity<TextInput>,
    pub vendor: Entity<Select>,
    pub status: Option<JreInfo>,
    pub action: Option<JreAction>,
}

pub struct SettingsState {
    pub tab: usize,
    pub sections: Vec<bool>,
    pub section_heights: Vec<f32>,
    pub bools: HashMap<String, bool>,
    pub language: Entity<Select>,
    pub theme: Entity<Select>,
    pub provider: Entity<Select>,
    pub memory_min: Entity<TextInput>,
    pub memory_max: Entity<TextInput>,
    pub console_limit: Entity<TextInput>,
    pub jvm_args: Entity<TextArea>,
    pub env_vars: EnvVarMap,
    pub env_rows: Vec<(u64, Entity<TextInput>, Entity<TextInput>)>,
    pub env_next_id: u64,
    pub saving: bool,
    pub jre_managed: HashMap<u8, bool>,
    pub jre_vendors: Rc<RefCell<HashMap<u8, String>>>,
    pub jre_cards: HashMap<u8, JreCardState>,
    pub jre_status_loaded: bool,
    pub jre_vendors_loaded: bool,
    pub jre_detecting: bool,
    pub notification_prefs: Rc<RefCell<NotificationPreferences>>,
    pub notification_title_slider: Entity<Slider>,
    pub notification_message_slider: Entity<Slider>,
    pub notification_duration_slider: Entity<Slider>,
}

impl SettingsState {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        bools: HashMap<String, bool>,
        language: Entity<Select>,
        theme: Entity<Select>,
        provider: Entity<Select>,
        memory_min: Entity<TextInput>,
        memory_max: Entity<TextInput>,
        console_limit: Entity<TextInput>,
        jvm_args: Entity<TextArea>,
        env_vars: EnvVarMap,
        env_rows: Vec<(u64, Entity<TextInput>, Entity<TextInput>)>,
        env_next_id: u64,
        jre_managed: HashMap<u8, bool>,
        jre_vendors: Rc<RefCell<HashMap<u8, String>>>,
        jre_cards: HashMap<u8, JreCardState>,
        notification_prefs: Rc<RefCell<NotificationPreferences>>,
        notification_title_slider: Entity<Slider>,
        notification_message_slider: Entity<Slider>,
        notification_duration_slider: Entity<Slider>,
    ) -> Self {
        Self {
            tab: 0,
            sections: vec![true; SECTION_COUNT],
            section_heights: vec![0.0; SECTION_COUNT],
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
            jre_managed,
            jre_vendors,
            jre_cards,
            jre_status_loaded: false,
            jre_vendors_loaded: false,
            jre_detecting: false,
            notification_prefs,
            notification_title_slider,
            notification_message_slider,
            notification_duration_slider,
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
    pub on_section: Rc<dyn Fn(usize, &mut Window, &mut App)>,
    pub on_bool: Rc<dyn Fn(&'static str, bool, &mut Window, &mut App)>,
    pub on_ram_step: Rc<dyn Fn(bool, f32, &mut Window, &mut App)>,
    pub on_env_add: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_env_remove: Rc<dyn Fn(u64, &mut Window, &mut App)>,
    pub on_save: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_jre_managed: Rc<dyn Fn(u8, bool, &mut Window, &mut App)>,
    pub on_jre_install: Rc<dyn Fn(u8, &mut Window, &mut App)>,
    pub on_jre_uninstall: Rc<dyn Fn(u8, &mut Window, &mut App)>,
    pub on_jre_detect: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_notification_pref: Rc<dyn Fn(NotificationPrefChange, &mut Window, &mut App)>,
    pub on_test_notification: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_measure_section: Rc<dyn Fn(usize, f32, &mut Window, &mut App)>,
}

fn jre_vendor_options(vendors: &[String]) -> Vec<SelectOption> {
    let mut options = vec![
        SelectOption::new("auto", "Automático (recomendado)")
            .subtitle("Usa Azul Zulu y Eclipse Temurin según su disponibilidad."),
    ];
    for id in vendors {
        options.push(SelectOption::new(id.clone(), vendor_label(id)).subtitle(vendor_hint(id)));
    }
    options
}

pub fn persist_env_vars(env_vars: &EnvVarMap) {
    let mut object = serde_json::Map::new();
    for entry in env_vars.borrow().values() {
        let key = entry.key.trim();
        if !key.is_empty() {
            object.insert(
                key.to_string(),
                serde_json::Value::String(entry.value.clone()),
            );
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
                        .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                            close(window, cx)
                        })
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
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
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
    state: &SettingsState,
    index: usize,
    icon: &'static str,
    title: &'static str,
    open: bool,
    handlers: &SettingsHandlers,
    content: AnyElement,
) -> AnyElement {
    let on_section = handlers.on_section.clone();
    let on_measure_section = handlers.on_measure_section.clone();
    Collapsible::new(
        SharedString::from(format!("settings-section-{index}")),
        title,
    )
    .icon(icon)
    .open(open)
    .content_height(state.section_heights[index])
    .on_measure(move |height, window, cx| {
        on_measure_section(index, height, window, cx);
    })
    .divider(true)
    .on_toggle(move |_next_open, _event, window, cx| on_section(index, window, cx))
    .render(tokens, content)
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

fn ram_selector(tokens: &Tokens, state: &SettingsState, handlers: &SettingsHandlers) -> AnyElement {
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
                    .child(div().flex_1().min_w(px(0.0)).child(entity))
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
                state,
                0,
                "icons/nav/sliders.svg",
                "General",
                state.sections[0],
                handlers,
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
                state,
                1,
                "icons/instance/database.svg",
                "Almacenamiento",
                state.sections[1],
                handlers,
                div()
                    .flex()
                    .flex_col()
                    .child(text_field(tokens, "Ubicación actual", "~/.cubic/instances"))
                    .child(hint(tokens, "Elige dónde guardar tus instancias. Puedes cambiar la carpeta cuando quieras."))
                    .into_any_element(),
            ),
            accordion(
                tokens,
                state,
                2,
                "icons/nav/pencil.svg",
                "Temas",
                state.sections[2],
                handlers,
                div()
                    .flex()
                    .flex_col()
                    .child(select_control(state.theme.clone()))
                    .child(hint(tokens, "Los temas personalizados se aplican en tiempo real."))
                    .into_any_element(),
            ),
            accordion(
                tokens,
                state,
                4,
                "icons/ui/download.svg",
                "Actualizaciones",
                state.sections[4],
                handlers,
                div()
                    .flex()
                    .flex_col()
                    .child(checkbox_row(tokens, state, handlers, "auto_updates", "Buscar actualizaciones al iniciar", true))
                    .child(hint(tokens, "Mantén el launcher actualizado para recibir las últimas mejoras."))
                    .into_any_element(),
            ),
            accordion(
                tokens,
                state,
                5,
                "icons/brand/cubic.svg",
                "Sobre Nosotros",
                state.sections[5],
                handlers,
                about_content(tokens),
            ),
        ],
    )
}

fn open_url(url: &'static str) {
    crate::services::tasks::spawn_blocking(move || {
        if let Err(error) = open::that_detached(url) {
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

fn minecraft_tab(
    tokens: &Tokens,
    state: &SettingsState,
    handlers: &SettingsHandlers,
) -> AnyElement {
    section_group(
        tokens,
        vec![
            accordion(
                tokens,
                state,
                6,
                "icons/instance/database.svg",
                "Rendimiento (RAM)",
                state.sections[6],
                handlers,
                ram_selector(tokens, state, handlers),
            ),
            accordion(
                tokens,
                state,
                7,
                "icons/instance/check-square.svg",
                "Opciones de Minecraft",
                state.sections[7],
                handlers,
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
                state,
                8,
                "icons/ui/download.svg",
                "Proveedor de descargas",
                state.sections[8],
                handlers,
                div()
                    .flex()
                    .flex_col()
                    .child(select_control(state.provider.clone()))
                    .into_any_element(),
            ),
            accordion(
                tokens,
                state,
                9,
                "icons/instance/terminal.svg",
                "Opciones de Consola",
                state.sections[9],
                handlers,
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
                state,
                10,
                "icons/instance/check-square.svg",
                "Perfiles de opciones",
                state.sections[10],
                handlers,
                div()
                    .text_size(px(11.2))
                    .text_color(tokens.text_secondary)
                    .child("Perfiles globales de options.txt para aplicar a las instancias.")
                    .into_any_element(),
            ),
        ],
    )
}

fn notification_range_field(
    tokens: &Tokens,
    label: &'static str,
    value: f32,
    unit: &'static str,
    slider: Entity<Slider>,
) -> AnyElement {
    let display = format!("{} ", value.round() as i32);
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .w_full()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .text_size(px(11.2))
                        .text_color(tokens.text_secondary)
                        .child(label),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(3.0))
                        .px(px(6.0))
                        .py(px(2.0))
                        .border_1()
                        .border_color(tokens.border)
                        .rounded(tokens.radius_sm)
                        .bg(tokens.bg_input)
                        .text_size(px(10.5))
                        .text_color(tokens.text_primary)
                        .child(display)
                        .child(div().text_color(tokens.text_muted).child(unit)),
                ),
        )
        .child(
            div()
                .w_full()
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(slider),
        )
        .into_any_element()
}

fn notification_preview_card(tokens: &Tokens, prefs: &NotificationPreferences) -> AnyElement {
    let title = "Así se ven tus avisos";
    let message = "Este es un mensaje de prueba. Puedes ajustar la posición, el tamaño y el título desde Personalizar.";
    let width = match prefs.size.as_str() {
        "normal" => 0.82,
        "wide" => 0.94,
        _ => 0.64,
    };
    let top = prefs.position.starts_with("top");
    let left = prefs.position.ends_with("left");
    let center = prefs.position.ends_with("center");
    let toast = div()
        .flex()
        .items_center()
        .gap(px(10.0))
        .w_full()
        .p(px(9.0))
        .pr(px(16.0))
        .rounded(px(22.0))
        .bg(tokens.toast_bg)
        .border_1()
        .border_color(tokens.toast_border)
        .shadow(vec![tokens.shadow_lg.to_box_shadow()])
        .overflow_hidden()
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .size(px(32.0))
                .rounded(px(22.0))
                .bg(tokens.info)
                .child(
                    svg()
                        .path("icons/ui/status-info.svg")
                        .size(px(13.0))
                        .text_color(tokens.on_info),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.0))
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(prefs.title_size.max(1.0)))
                        .font(tokens.font(if prefs.bold_title {
                            tokens.font_weight_bold
                        } else {
                            tokens.font_weight_normal
                        }))
                        .text_color(tokens.text_primary)
                        .line_height(relative(1.35))
                        .whitespace_normal()
                        .child(if prefs.uppercase_title {
                            title.to_uppercase()
                        } else {
                            title.to_string()
                        }),
                )
                .child(
                    div()
                        .text_size(px(prefs.message_size.max(1.0)))
                        .text_color(tokens.text_secondary)
                        .line_height(relative(1.45))
                        .whitespace_normal()
                        .max_h(px(72.0))
                        .overflow_hidden()
                        .child(message),
                ),
        );
    let row = div()
        .absolute()
        .left(px(0.0))
        .right(px(0.0))
        .flex()
        .px(px(10.0))
        .when(top, |this| this.top(px(10.0)))
        .when(!top, |this| this.bottom(px(10.0)))
        .when(left, |this| this.justify_start())
        .when(center, |this| this.justify_center())
        .when(!left && !center, |this| this.justify_end())
        .child(div().w(relative(width)).child(toast));
    div()
        .relative()
        .h(px(156.0))
        .w_full()
        .border_1()
        .border_color(tokens.border)
        .rounded(tokens.radius_sm)
        .bg(tokens.bg_input)
        .shadow(vec![tokens.shadow_inset.to_box_shadow()])
        .overflow_hidden()
        .child(row)
        .into_any_element()
}

fn notification_settings_content(
    tokens: &Tokens,
    state: &SettingsState,
    handlers: &SettingsHandlers,
) -> AnyElement {
    let prefs = state.notification_prefs.borrow().clone();
    let enabled_handler = handlers.on_notification_pref.clone();
    let enabled_switch = Switch::new("notification-enabled", prefs.enabled)
        .on_toggle(move |value, window, cx| {
            enabled_handler(NotificationPrefChange::Enabled(value), window, cx);
        })
        .render(tokens);

    let mut root = div()
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .cursor_pointer()
                .child(enabled_switch)
                .child(
                    div()
                        .text_size(px(11.9))
                        .text_color(tokens.text_secondary)
                        .child("Personalizar notificaciones"),
                ),
        )
        .child(
            div()
                .mt(px(6.0))
                .pl(px(48.0))
                .text_size(px(10.5))
                .text_color(tokens.text_muted)
                .whitespace_normal()
                .child("Al desactivarlo, vuelven las notificaciones clásicas y se conservan tus ajustes."),
        );

    if prefs.enabled {
        let heading = |text: &'static str| {
            div()
                .mb(px(10.0))
                .text_size(px(9.8))
                .font(tokens.font(tokens.font_weight_bold))
                .text_color(tokens.text_muted)
                .child(text.to_uppercase())
        };
        let positions = [
            ("top-left", "Arriba a la izquierda"),
            ("top-center", "Arriba en el centro"),
            ("top-right", "Arriba a la derecha"),
            ("bottom-left", "Abajo a la izquierda"),
            ("bottom-center", "Abajo en el centro"),
            ("bottom-right", "Abajo a la derecha"),
        ];
        let position_cells: Vec<AnyElement> = positions
            .into_iter()
            .enumerate()
            .map(|(index, (pos, label))| {
                let active = prefs.position == pos;
                let handler = handlers.on_notification_pref.clone();
                let mut cell = div()
                    .id(("notification-position", index))
                    .flex()
                    .h(px(34.0))
                    .w_full()
                    .rounded(tokens.radius_sm)
                    .border_1()
                    .border_color(if active { tokens.accent } else { tokens.border })
                    .bg(if active {
                        tokens.accent_rgb.with_alpha(0.12)
                    } else {
                        tokens.bg_input
                    })
                    .cursor_pointer()
                    .hover(move |style| {
                        if active {
                            style
                        } else {
                            style.border_color(tokens.text_muted)
                        }
                    })
                    .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                        cx.stop_propagation();
                        handler(
                            NotificationPrefChange::Position(pos.to_string()),
                            window,
                            cx,
                        );
                    })
                    .aria_label(label)
                    .child(div().w(px(16.0)).h(px(5.0)).m(px(5.0)).rounded(px(3.0)).bg(
                        if active {
                            tokens.accent
                        } else {
                            tokens.text_muted
                        },
                    ));
                if pos.starts_with("top") {
                    cell = cell.items_start();
                } else {
                    cell = cell.items_end();
                }
                if pos.ends_with("left") {
                    cell = cell.justify_start();
                } else if pos.ends_with("center") {
                    cell = cell.justify_center();
                } else {
                    cell = cell.justify_end();
                }
                cell.into_any_element()
            })
            .collect();

        let sizes = [
            ("compact", "Compacto"),
            ("normal", "Normal"),
            ("wide", "Amplio"),
        ];
        let size_buttons: Vec<AnyElement> = sizes
            .into_iter()
            .map(|(value, label)| {
                let active = prefs.size == value;
                let handler = handlers.on_notification_pref.clone();
                div()
                    .id(SharedString::from(format!("notification-size-{value}")))
                    .flex()
                    .items_center()
                    .justify_center()
                    .flex_1()
                    .py(px(5.0))
                    .rounded(tokens.radius_sm)
                    .border_1()
                    .border_color(if active { tokens.accent } else { tokens.border })
                    .bg(if active {
                        tokens.accent
                    } else {
                        tokens.bg_input
                    })
                    .text_size(px(11.2))
                    .font(tokens.font(tokens.font_weight_medium))
                    .text_color(if active {
                        tokens.accent_text
                    } else {
                        tokens.text_secondary
                    })
                    .cursor_pointer()
                    .hover(move |style| {
                        if active {
                            style
                        } else {
                            style.text_color(tokens.text_primary)
                        }
                    })
                    .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                        cx.stop_propagation();
                        handler(NotificationPrefChange::Size(value.to_string()), window, cx);
                    })
                    .child(label)
                    .into_any_element()
            })
            .collect();

        let title_case_handler = handlers.on_notification_pref.clone();
        let bold_handler = handlers.on_notification_pref.clone();
        root = root
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .pt(px(11.0))
                    .mt(px(8.0))
                    .border_t_1()
                    .border_color(tokens.border)
                    .child(heading("Ubicación y tamaño"))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(px(11.2))
                                    .font(tokens.font(tokens.font_weight_medium))
                                    .text_color(tokens.text_secondary)
                                    .child("Posición"),
                            )
                            .child(
                                div()
                                    .grid()
                                    .grid_cols(3)
                                    .gap(px(6.0))
                                    .w_full()
                                    .children(position_cells),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(px(11.2))
                                    .font(tokens.font(tokens.font_weight_medium))
                                    .text_color(tokens.text_secondary)
                                    .child("Tamaño del cuadro"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap(px(6.0))
                                    .w_full()
                                    .children(size_buttons),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .pt(px(11.0))
                    .mt(px(8.0))
                    .border_t_1()
                    .border_color(tokens.border)
                    .child(heading("Texto"))
                    .child(notification_range_field(
                        tokens,
                        "Tamaño del título",
                        prefs.title_size,
                        "px",
                        state.notification_title_slider.clone(),
                    ))
                    .child(notification_range_field(
                        tokens,
                        "Tamaño del mensaje",
                        prefs.message_size,
                        "px",
                        state.notification_message_slider.clone(),
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(12.0))
                            .child(
                                Checkbox::new(
                                    "notification-uppercase-title",
                                    prefs.uppercase_title,
                                )
                                .label("Título en mayúsculas")
                                .on_toggle(move |value, window, cx| {
                                    title_case_handler(
                                        NotificationPrefChange::UppercaseTitle(value),
                                        window,
                                        cx,
                                    );
                                })
                                .render(tokens),
                            )
                            .child(
                                Checkbox::new("notification-bold-title", prefs.bold_title)
                                    .label("Título en negrita")
                                    .on_toggle(move |value, window, cx| {
                                        bold_handler(
                                            NotificationPrefChange::BoldTitle(value),
                                            window,
                                            cx,
                                        );
                                    })
                                    .render(tokens),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .pt(px(11.0))
                    .mt(px(8.0))
                    .border_t_1()
                    .border_color(tokens.border)
                    .child(heading("Comportamiento"))
                    .child(notification_range_field(
                        tokens,
                        "Duración",
                        prefs.duration_seconds,
                        "s",
                        state.notification_duration_slider.clone(),
                    ))
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(tokens.text_muted)
                            .whitespace_normal()
                            .child("Aplica a los avisos temporales; las descargas siguen visibles hasta terminar."),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .pt(px(11.0))
                    .mt(px(8.0))
                    .border_t_1()
                    .border_color(tokens.border)
                    .child(heading("Vista previa"))
                    .child(notification_preview_card(tokens, &prefs))
                    .child(
                        div()
                            .text_size(px(10.1))
                            .text_color(tokens.text_muted)
                            .child(format!(
                                "Se oculta a los {} s",
                                prefs.duration_seconds.round() as i32
                            )),
                    ),
            );
    }

    let test_notification = handlers.on_test_notification.clone();
    let reset_handler = handlers.on_notification_pref.clone();
    let reset_prefs = state.notification_prefs.clone();
    root = root.child(
        div()
            .flex()
            .flex_wrap()
            .gap(px(8.0))
            .pt(px(12.0))
            .mt(px(12.0))
            .border_t_1()
            .border_color(tokens.border)
            .child(
                div()
                    .id("notification-test")
                    .px(px(10.0))
                    .py(px(5.0))
                    .rounded(tokens.radius_sm)
                    .border_1()
                    .border_color(tokens.accent_rgb.with_alpha(0.3))
                    .bg(tokens.accent_rgb.with_alpha(0.08))
                    .text_size(px(11.2))
                    .font(tokens.font(tokens.font_weight_medium))
                    .text_color(tokens.accent)
                    .cursor_pointer()
                    .hover(|style| {
                        style
                            .bg(tokens.accent_rgb.with_alpha(0.15))
                            .border_color(tokens.accent)
                    })
                    .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                        cx.stop_propagation();
                        test_notification(window, cx);
                    })
                    .child("Probar notificación"),
            )
            .child(
                div()
                    .id("notification-reset")
                    .px(px(10.0))
                    .py(px(5.0))
                    .rounded(tokens.radius_sm)
                    .border_1()
                    .border_color(tokens.border)
                    .bg(tokens.bg_input)
                    .text_size(px(11.2))
                    .font(tokens.font(tokens.font_weight_medium))
                    .text_color(tokens.text_primary)
                    .cursor_pointer()
                    .hover(|style| style.bg(tokens.surface_hover))
                    .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                        cx.stop_propagation();
                        reset_prefs
                            .borrow_mut()
                            .clone_from(&NotificationPreferences::default());
                        reset_handler(NotificationPrefChange::Reset, window, cx);
                    })
                    .child("Restablecer notificaciones"),
            ),
    );

    root.into_any_element()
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
                state,
                11,
                "icons/ui/interface.svg",
                "Interfaz",
                state.sections[11],
                handlers,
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
                state,
                12,
                "icons/ui/bell.svg",
                "Notificaciones",
                state.sections[12],
                handlers,
                notification_settings_content(tokens, state, handlers),
            ),
        ],
    )
}

fn advanced_content(
    tokens: &Tokens,
    state: &SettingsState,
    handlers: &SettingsHandlers,
) -> AnyElement {
    let mut env_section = div().flex().flex_col().flex_shrink_0().child(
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
                        .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                            on_remove(id, window, cx)
                        })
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
            .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                on_add(window, cx)
            })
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
                .mb(px(12.0))
                .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(state.jvm_args.clone()),
        )
        .child(env_section)
        .into_any_element()
}

fn jre_spinner(id: impl Into<gpui::ElementId> + 'static, color: gpui::Hsla) -> AnyElement {
    svg()
        .path("icons/ui/loader.svg")
        .size(px(12.0))
        .text_color(color)
        .with_animation(
            id,
            Animation::new(Duration::from_millis(700)).repeat_synced(),
            |svg, delta| svg.with_transformation(gpui::Transformation::rotate(percentage(delta))),
        )
        .into_any_element()
}

fn jre_card(
    tokens: &Tokens,
    state: &JreCardState,
    version: u8,
    managed: bool,
    vendor: &str,
    handlers: &SettingsHandlers,
) -> AnyElement {
    let version_index = version as usize;
    let managed_handler = handlers.on_jre_managed.clone();
    let external_handler = handlers.on_jre_managed.clone();
    let toggle_button = move |id: (&'static str, usize),
                              label: &'static str,
                              active: bool,
                              handler: Rc<dyn Fn(u8, bool, &mut Window, &mut App)>,
                              value: bool| {
        div()
            .id(id)
            .px(px(10.0))
            .py(px(4.0))
            .rounded(tokens.radius_sm)
            .border_1()
            .border_color(if active { tokens.accent } else { tokens.border })
            .bg(if active {
                tokens.accent
            } else {
                tokens.bg_input
            })
            .text_size(px(11.2))
            .font(tokens.font(gpui::FontWeight(600.0)))
            .text_color(if active {
                tokens.accent_text
            } else {
                tokens.text_secondary
            })
            .cursor_pointer()
            .hover(|style| {
                if active {
                    style
                } else {
                    style.text_color(tokens.text_primary)
                }
            })
            .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                handler(version, value, window, cx);
            })
            .child(label)
            .into_any_element()
    };

    let header = div()
        .flex()
        .items_center()
        .justify_between()
        .mb(px(10.0))
        .child(
            div()
                .text_size(px(14.4))
                .font(tokens.font(gpui::FontWeight(600.0)))
                .text_color(tokens.text_primary)
                .child(format!("Java {version}")),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(toggle_button(
                    ("jre-managed", version_index),
                    "Administrado",
                    managed,
                    managed_handler,
                    true,
                ))
                .child(toggle_button(
                    ("jre-external", version_index),
                    "Externo",
                    !managed,
                    external_handler,
                    false,
                )),
        );

    let body: AnyElement = if managed {
        let status_area: AnyElement = match &state.status {
            None => div()
                .text_size(px(12.8))
                .text_color(tokens.text_muted)
                .child("...")
                .into_any_element(),
            Some(status) if status.installed => {
                let mut version_text = format!(
                    "Versión instalada: {}",
                    status.java_version.as_deref().unwrap_or("?")
                );
                if let Some(vendor_id) = status.vendor.as_deref() {
                    version_text.push_str(&format!(" · Proveedor: {}", vendor_label(vendor_id)));
                }
                let uninstalling = state.action == Some(JreAction::Uninstalling);
                let uninstall_handler = handlers.on_jre_uninstall.clone();
                let uninstall_button = div()
                    .id(("jre-uninstall", version_index))
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(6.0))
                    .whitespace_nowrap()
                    .px(px(12.0))
                    .py(px(4.0))
                    .rounded(tokens.radius_sm)
                    .border_1()
                    .border_color(tokens.error_rgb.with_alpha(0.2))
                    .bg(tokens.error_rgb.with_alpha(0.1))
                    .text_size(px(12.0))
                    .font(tokens.font(gpui::FontWeight(600.0)))
                    .text_color(tokens.error)
                    .when(uninstalling, |this| this.opacity(0.5).cursor_not_allowed())
                    .when(!uninstalling, |this| {
                        this.cursor_pointer()
                            .hover(|style| style.bg(tokens.error).text_color(tokens.accent_text))
                            .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                                cx.stop_propagation();
                                uninstall_handler(version, window, cx);
                            })
                    })
                    .when(uninstalling, |this| {
                        this.child(jre_spinner(
                            ("jre-spinner-uninstall", version_index),
                            tokens.error,
                        ))
                        .child("Desinstalando...")
                    })
                    .when(!uninstalling, |this| this.child("Desinstalar"));

                let vendor_mismatch = vendor != "auto"
                    && status
                        .vendor
                        .as_deref()
                        .is_some_and(|installed| !installed.is_empty() && installed != vendor);

                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .text_size(px(12.8))
                                    .text_color(tokens.success)
                                    .child(version_text),
                            )
                            .child(uninstall_button),
                    )
                    .when(status.vulnerable, |this| {
                        this.child(
                            div()
                                .mt(px(6.0))
                                .text_size(px(12.0))
                                .text_color(tokens.error)
                                .child("Afectado por CVE-2026-114938. Desinstala y vuelve a instalar para obtener un build corregido."),
                        )
                    })
                    .when(vendor_mismatch, |this| {
                        this.child(
                            div()
                                .mt(px(6.0))
                                .text_size(px(12.0))
                                .text_color(tokens.text_muted)
                                .child(format!(
                                    "Desinstala y vuelve a instalar para usar {}.",
                                    vendor_label(vendor)
                                )),
                        )
                    })
                    .into_any_element()
            }
            Some(_) => {
                let installing = state.action == Some(JreAction::Installing);
                let install_handler = handlers.on_jre_install.clone();
                let install_button = div()
                    .id(("jre-install", version_index))
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(6.0))
                    .whitespace_nowrap()
                    .px(px(14.0))
                    .py(px(5.0))
                    .rounded(tokens.radius_sm)
                    .bg(tokens.accent)
                    .text_size(px(12.0))
                    .font(tokens.font(gpui::FontWeight(600.0)))
                    .text_color(tokens.accent_text)
                    .when(installing, |this| this.opacity(0.5).cursor_not_allowed())
                    .when(!installing, |this| {
                        this.cursor_pointer()
                            .hover(|style| style.opacity(0.85))
                            .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                                cx.stop_propagation();
                                install_handler(version, window, cx);
                            })
                    })
                    .when(installing, |this| {
                        this.child(jre_spinner(
                            ("jre-spinner-install", version_index),
                            tokens.accent_text,
                        ))
                        .child("Instalando...")
                    })
                    .when(!installing, |this| this.child("Instalar"));
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .text_size(px(12.8))
                            .text_color(tokens.text_secondary)
                            .child("No instalado"),
                    )
                    .child(install_button)
                    .into_any_element()
            }
        };
        div()
            .flex()
            .flex_col()
            .pt(px(4.0))
            .child(
                div()
                    .w_full()
                    .flex_shrink_0()
                    .mb(px(10.0))
                    .child(state.vendor.clone()),
            )
            .child(status_area)
            .into_any_element()
    } else {
        div()
            .flex()
            .flex_col()
            .pt(px(4.0))
            .child(
                div()
                    .mb(px(6.0))
                    .text_size(px(12.8))
                    .text_color(tokens.text_secondary)
                    .child(format!("Ruta de Java {version}")),
            )
            .child(state.path.clone())
            .into_any_element()
    };

    div()
        .flex()
        .flex_col()
        .w_full()
        .flex_shrink_0()
        .p(px(12.0))
        .mb(px(10.0))
        .min_h(px(60.0))
        .rounded(tokens.radius_sm)
        .border_1()
        .border_color(tokens.border)
        .bg(tokens.bg_card)
        .shadow(vec![tokens.shadow_sm.to_box_shadow()])
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(header)
        .child(body)
        .into_any_element()
}

fn java_tab(tokens: &Tokens, state: &SettingsState, handlers: &SettingsHandlers) -> AnyElement {
    let cards = JRE_VERSIONS.into_iter().filter_map(|version| {
        let card = state.jre_cards.get(&version)?;
        let managed = state.jre_managed.get(&version).copied().unwrap_or(true);
        let vendor = state
            .jre_vendors
            .borrow()
            .get(&version)
            .cloned()
            .unwrap_or_else(|| "auto".to_string());
        Some(jre_card(tokens, card, version, managed, &vendor, handlers))
    });

    let detect_handler = handlers.on_jre_detect.clone();
    let detecting = state.jre_detecting;

    section_group(
        tokens,
        vec![
            accordion(
                tokens,
                state,
                13,
                "icons/instance/terminal.svg",
                "Entornos Java (Runtimes)",
                state.sections[13],
                handlers,
                div()
                    .flex()
                    .flex_col()
                    .children(cards)
                    .child(
                        div()
                            .mt(px(12.0))
                            .flex_shrink_0()
                            .child(
                                div()
                                    .id("jre-detect")
                                    .flex()
                                    .px(px(12.0))
                                    .py(px(6.0))
                                    .rounded(tokens.radius_sm)
                                    .border_1()
                                    .border_color(tokens.border)
                                    .bg(tokens.bg_input)
                                    .text_size(px(11.2))
                                    .font(tokens.font(gpui::FontWeight(600.0)))
                                    .text_color(tokens.text_secondary)
                                    .when(detecting, |this| {
                                        this.opacity(0.5).cursor_not_allowed()
                                    })
                                    .when(!detecting, |this| {
                                        this.cursor_pointer()
                                            .hover(|style| {
                                                style
                                                    .text_color(tokens.text_primary)
                                                    .border_color(tokens.text_muted)
                                            })
                                            .on_mouse_down(
                                                gpui::MouseButton::Left,
                                                move |_event, window, cx| {
                                                    cx.stop_propagation();
                                                    detect_handler(window, cx);
                                                },
                                            )
                                    })
                                    .child("Detectar Rutas"),
                            ),
                    )
                    .child(
                        div()
                            .mt(px(12.0))
                            .w_full()
                            .text_center()
                            .text_size(px(11.2))
                            .text_color(tokens.text_muted)
                            .opacity(0.7)
                            .child("Runtimes de Java proporcionados por Azul, Eclipse Temurin, BellSoft y GraalVM mediante foojay."),
                    )
                    .child(
                        div()
                            .mt(px(8.0))
                            .text_size(px(12.0))
                            .text_color(tokens.text_secondary)
                            .cursor_pointer()
                            .hover(|style| style.text_color(tokens.text_primary))
                            .on_mouse_down(gpui::MouseButton::Left, |_event, _window, cx| {
                                cx.stop_propagation();
                                open_url("https://www.cubiclauncher.org/docs/java");
                            })
                            .child("No sabes que es Java? Revisa nuestra documentacion en https://cubiclauncher.org/docs/java"),
                    )
                    .into_any_element(),
            ),
            accordion(
                tokens,
                state,
                14,
                "icons/nav/settings.svg",
                "Avanzado",
                state.sections[14],
                handlers,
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
                    SelectOption::new("official", "Oficial (Mojang)")
                        .subtitle("Servidores oficiales. Recomendado fuera de China."),
                    SelectOption::new("bmclapi", "BMCLAPI (China)")
                        .subtitle("Espejo para jugadores en China con descargas lentas."),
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
            TextArea::new(
                cx,
                tokens.clone(),
                "settings-jvm-args",
                "-Xmx2G -Xms1G ...",
                jvm_args_value,
            )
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

        let default_vendors: Vec<String> = DEFAULT_JRE_VENDORS
            .iter()
            .map(|vendor| vendor.to_string())
            .collect();
        let mut jre_managed = HashMap::new();
        let jre_vendors: Rc<RefCell<HashMap<u8, String>>> = Rc::new(RefCell::new(HashMap::new()));
        let mut jre_cards = HashMap::new();
        for version in JRE_VERSIONS {
            let managed = doc
                .get(&format!("jre{version}_managed"))
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(true);
            jre_managed.insert(version, managed);
            let vendor_value = get_str(&format!("jre{version}_vendor"), "auto");
            jre_vendors
                .borrow_mut()
                .insert(version, vendor_value.clone());
            let path_key = format!("jre{version}_path");
            let path_value = get_str(&path_key, "");
            let path = cx.new(|cx| {
                TextInput::new(
                    cx,
                    tokens.clone(),
                    SharedString::from(format!("settings-jre-path-{version}")),
                    "Ruta de Java",
                    path_value,
                )
                .on_change(move |value, _window, _cx| {
                    save_setting_value(&path_key, serde_json::Value::String(value.to_string()));
                })
            });
            let vendor_key = format!("jre{version}_vendor");
            let vendors_state = jre_vendors.clone();
            let vendor = cx.new(|cx| {
                Select::new(
                    cx,
                    tokens.clone(),
                    SharedString::from(format!("settings-jre-vendor-{version}")),
                    vendor_value,
                    jre_vendor_options(&default_vendors),
                )
                .label("Proveedor de Java")
                .compact(true)
                .on_change(move |value, _window, _cx| {
                    let value = value.to_string();
                    vendors_state.borrow_mut().insert(version, value.clone());
                    save_setting_value(&vendor_key, serde_json::Value::String(value.clone()));
                })
            });
            jre_cards.insert(
                version,
                JreCardState {
                    version,
                    path,
                    vendor,
                    status: None,
                    action: None,
                },
            );
        }

        let notification_prefs =
            Rc::new(RefCell::new(notifications::preferences_from_document(doc)));
        let initial_prefs = notification_prefs.borrow().clone();
        let title_prefs = notification_prefs.clone();
        let weak_title = cx.weak_entity();
        let notification_title_slider = cx.new(|cx| {
            Slider::new(
                cx,
                tokens.clone(),
                "notification-title-size",
                initial_prefs.title_size,
                12.0,
                24.0,
                1.0,
            )
            .on_change(move |value, _window, cx| {
                apply_notification_change(
                    &title_prefs,
                    NotificationPrefChange::TitleSize(value.round()),
                    cx,
                );
                weak_title.update(cx, |_view, cx| cx.notify()).ok();
            })
        });
        let message_prefs = notification_prefs.clone();
        let weak_message = cx.weak_entity();
        let notification_message_slider = cx.new(|cx| {
            Slider::new(
                cx,
                tokens.clone(),
                "notification-message-size",
                initial_prefs.message_size,
                11.0,
                22.0,
                1.0,
            )
            .on_change(move |value, _window, cx| {
                apply_notification_change(
                    &message_prefs,
                    NotificationPrefChange::MessageSize(value.round()),
                    cx,
                );
                weak_message.update(cx, |_view, cx| cx.notify()).ok();
            })
        });
        let duration_prefs = notification_prefs.clone();
        let weak_duration = cx.weak_entity();
        let notification_duration_slider = cx.new(|cx| {
            Slider::new(
                cx,
                tokens.clone(),
                "notification-duration",
                initial_prefs.duration_seconds,
                3.0,
                30.0,
                1.0,
            )
            .on_change(move |value, _window, cx| {
                apply_notification_change(
                    &duration_prefs,
                    NotificationPrefChange::DurationSeconds(value.round()),
                    cx,
                );
                weak_duration.update(cx, |_view, cx| cx.notify()).ok();
            })
        });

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
            jre_managed,
            jre_vendors,
            jre_cards,
            notification_prefs,
            notification_title_slider,
            notification_message_slider,
            notification_duration_slider,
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

    fn refresh_jre_statuses(&mut self, cx: &mut gpui::Context<Self>) {
        let handle = tasks::spawn_blocking(java::detect_statuses);
        cx.spawn(async move |this, cx| {
            let statuses = handle.await.unwrap_or_default();
            this.update(cx, |view, cx| {
                for status in statuses {
                    if let Some(card) = view.state.jre_cards.get_mut(&status.version) {
                        card.status = Some(status);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn load_jre_vendors(&mut self, cx: &mut gpui::Context<Self>) {
        let handle = tasks::spawn(async { java::available_vendors().await });
        cx.spawn(async move |this, cx| {
            let vendors = handle.await.unwrap_or_default();
            this.update(cx, |view, cx| {
                for version in JRE_VERSIONS {
                    let defaults: Vec<String> = DEFAULT_JRE_VENDORS
                        .iter()
                        .map(|vendor| vendor.to_string())
                        .collect();
                    let available = vendors
                        .get(&version)
                        .filter(|list| !list.is_empty())
                        .cloned()
                        .unwrap_or(defaults);
                    let selected = view
                        .state
                        .jre_vendors
                        .borrow()
                        .get(&version)
                        .cloned()
                        .unwrap_or_else(|| "auto".to_string());
                    if let Some(card) = view.state.jre_cards.get_mut(&version) {
                        card.vendor.update(cx, |select, cx| {
                            select.set_options(jre_vendor_options(&available), cx);
                            if selected != "auto" {
                                select.set_value(selected, cx);
                            }
                        });
                    }
                }
                view.state.jre_vendors_loaded = true;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn detect_jre_paths(&mut self, cx: &mut gpui::Context<Self>) {
        if self.state.jre_detecting {
            return;
        }
        self.state.jre_detecting = true;
        let handle = tasks::spawn_blocking(java::detect_system_paths);
        cx.spawn(async move |this, cx| {
            let paths = handle.await.unwrap_or_default();
            this.update(cx, |view, cx| {
                view.state.jre_detecting = false;
                for (version, path) in paths {
                    if let Some(card) = view.state.jre_cards.get_mut(&version) {
                        card.path.update(cx, |input, cx| {
                            input.set_value(path.clone(), cx);
                        });
                        save_setting_value(
                            &format!("jre{version}_path"),
                            serde_json::Value::String(path),
                        );
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

impl gpui::Render for SettingsView {
    fn render(&mut self, _window: &mut Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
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
                        if index == 3 {
                            if !view.state.jre_status_loaded {
                                view.state.jre_status_loaded = true;
                                view.refresh_jre_statuses(cx);
                            }
                            if !view.state.jre_vendors_loaded {
                                view.load_jre_vendors(cx);
                            }
                        }
                        cx.notify();
                    });
                })
            },
            on_section: {
                let entity = entity.clone();
                Rc::new(move |index, _window, cx| {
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
                        save_setting_value(key, serde_json::json!((next * 1024.0).round() as u32));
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
                        entity.update(cx, |view, cx| {
                            if view.state.saving {
                                view.state.saving = false;
                                cx.notify();
                            }
                        });
                    })
                    .detach();
                })
            },
            on_jre_managed: {
                let entity = entity.clone();
                Rc::new(move |version, managed, _window, cx| {
                    entity.update(cx, |view, cx| {
                        view.state.jre_managed.insert(version, managed);
                        save_setting_bool(&format!("jre{version}_managed"), managed);
                        cx.notify();
                    });
                })
            },
            on_jre_install: {
                let entity = entity.clone();
                Rc::new(move |version, _window, cx| {
                    entity.update(cx, |view, cx| {
                        let Some(card) = view.state.jre_cards.get_mut(&version) else {
                            return;
                        };
                        if card.action.is_some() {
                            return;
                        }
                        card.action = Some(JreAction::Installing);
                        let vendor = view
                            .state
                            .jre_vendors
                            .borrow()
                            .get(&version)
                            .cloned()
                            .unwrap_or_else(|| "auto".to_string());
                        cx.notify();
                        let handle = tasks::spawn(async move {
                            let preferred = (vendor != "auto").then_some(vendor);
                            java::install(version, preferred).await
                        });
                        cx.spawn(async move |this, cx| {
                            let result = handle.await;
                            if let Ok(Err(error)) = &result {
                                eprintln!("Error instalando Java {version}: {error}");
                            }
                            this.update(cx, |view, cx| {
                                if let Some(card) = view.state.jre_cards.get_mut(&version) {
                                    card.action = None;
                                }
                                view.refresh_jre_statuses(cx);
                                cx.notify();
                            })
                            .ok();
                        })
                        .detach();
                    });
                })
            },
            on_jre_uninstall: {
                let entity = entity.clone();
                Rc::new(move |version, _window, cx| {
                    entity.update(cx, |view, cx| {
                        let Some(card) = view.state.jre_cards.get_mut(&version) else {
                            return;
                        };
                        if card.action.is_some() {
                            return;
                        }
                        card.action = Some(JreAction::Uninstalling);
                        cx.notify();
                        let handle = tasks::spawn(async move { java::uninstall(version).await });
                        cx.spawn(async move |this, cx| {
                            let result = handle.await;
                            if let Ok(Err(error)) = &result {
                                eprintln!("Error desinstalando Java {version}: {error}");
                            }
                            this.update(cx, |view, cx| {
                                if let Some(card) = view.state.jre_cards.get_mut(&version) {
                                    card.action = None;
                                }
                                view.refresh_jre_statuses(cx);
                                cx.notify();
                            })
                            .ok();
                        })
                        .detach();
                    });
                })
            },
            on_jre_detect: {
                let entity = entity.clone();
                Rc::new(move |_window, cx| {
                    entity.update(cx, |view, cx| {
                        view.detect_jre_paths(cx);
                    });
                })
            },
            on_notification_pref: {
                let entity = entity.clone();
                let prefs = self.state.notification_prefs.clone();
                Rc::new(move |change, _window, cx| {
                    apply_notification_change(&prefs, change, cx);
                    entity.update(cx, |view, cx| {
                        let snapshot = view.state.notification_prefs.borrow().clone();
                        view.state
                            .notification_title_slider
                            .update(cx, |slider, cx| slider.set_value(snapshot.title_size, cx));
                        view.state
                            .notification_message_slider
                            .update(cx, |slider, cx| slider.set_value(snapshot.message_size, cx));
                        view.state
                            .notification_duration_slider
                            .update(cx, |slider, cx| {
                                slider.set_value(snapshot.duration_seconds, cx)
                            });
                        cx.notify();
                    });
                })
            },
            on_test_notification: Rc::new(move |_window, cx| {
                notifications::show_info(
                    "Así se ven tus avisos",
                    "Este es un mensaje de prueba. Puedes ajustar la posición, el tamaño y el título desde Personalizar.",
                );
                cx.refresh_windows();
            }),
            on_measure_section: {
                let entity = entity.clone();
                Rc::new(move |index, height, window, cx| {
                    let entity = entity.clone();
                    window.defer(cx, move |_window, cx| {
                        entity.update(cx, |view, cx| {
                            let Some(slot) = view.state.section_heights.get_mut(index) else {
                                return;
                            };
                            if (*slot - height).abs() > 0.5 {
                                *slot = height;
                                cx.notify();
                            }
                        });
                    });
                })
            },
        };
        render(&self.tokens, &self.state, &handlers, &self.version)
    }
}
