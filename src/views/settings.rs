use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use tokio::sync::mpsc;

use crate::services::i18n;
use crate::services::instances::{save_setting_bool, save_setting_value};
use crate::services::interface::{
    FONT_THEME, INTERFACE_DENSITIES, INTERFACE_SCALES, InterfacePreferences, PROJECT_FONTS,
    density_spacing,
};
use crate::services::java::{
    self, DEFAULT_JRE_VENDORS, JRE_VERSIONS, JreInfo, vendor_hint, vendor_label,
};
use crate::services::minecraft_options;
use crate::services::options_profiles;
use crate::services::storage;
use crate::services::system::{self, RecommendedRam};
use crate::services::tasks;
use crate::views::settings_options::{
    self, OptionsCallbacks, OptionsHandlers, OptionsProfilesState,
};
use crate::views::settings_storage::{
    self, StorageHandlers, StorageState, files_label, format_bytes, usage_label,
};
use crate::views::settings_theme;

use gpui::prelude::FluentBuilder;
use gpui::{
    Animation, AnimationExt, AnyElement, App, AppContext, Entity, InteractiveElement, IntoElement,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, div, percentage, px,
    relative, svg,
};

use crate::callbacks::*;
use crate::components::input::{Checkbox, TextInput};
use crate::components::select::{Select, SelectOption, SelectStatus};
use crate::components::textarea::TextArea;
use crate::components::{Collapsible, SegmentedControl, SegmentedOption};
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
    pub animating_sections: Vec<bool>,
    pub section_animation_ids: Vec<u64>,
    pub section_heights: Vec<f32>,
    pub bools: HashMap<String, bool>,
    pub language: Entity<Select>,
    pub language_downloading: Option<String>,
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
    pub jre_available_vendors: HashMap<u8, Vec<String>>,
    pub jre_cards: HashMap<u8, JreCardState>,
    pub jre_status_loaded: bool,
    pub jre_vendors_loaded: bool,
    pub jre_detecting: bool,
    pub interface_prefs: Rc<RefCell<InterfacePreferences>>,
    pub font_select: Entity<Select>,
    pub storage: StorageState,
    pub memory_min_value: f32,
    pub memory_max_value: f32,
    pub recommended_ram: Option<RecommendedRam>,
    pub ram_loading: bool,
    pub jvm_args_value: String,
    pub options: OptionsProfilesState,
    pub theme_id: String,
    pub update_channel: String,
    pub update_status_key: &'static str,
    pub update_available_version: Option<String>,
    pub update_progress_percent: Option<u64>,
    pub update_last_checked: Option<i64>,
    pub update_error_check: bool,
    pub update_actions_blocked: bool,
    pub update_show_retry: bool,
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
        interface_prefs: Rc<RefCell<InterfacePreferences>>,
        font_select: Entity<Select>,
        options: OptionsProfilesState,
    ) -> Self {
        Self {
            tab: 0,
            sections: vec![true; SECTION_COUNT],
            animating_sections: vec![false; SECTION_COUNT],
            section_animation_ids: vec![0; SECTION_COUNT],
            section_heights: vec![0.0; SECTION_COUNT],
            bools,
            language,
            language_downloading: None,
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
            jre_available_vendors: JRE_VERSIONS
                .into_iter()
                .map(|version| {
                    (
                        version,
                        DEFAULT_JRE_VENDORS
                            .iter()
                            .map(|vendor| vendor.to_string())
                            .collect(),
                    )
                })
                .collect(),
            jre_cards,
            jre_status_loaded: false,
            jre_vendors_loaded: false,
            jre_detecting: false,
            interface_prefs,
            font_select,
            storage: StorageState::default(),
            memory_min_value: 1.0,
            memory_max_value: 2.0,
            recommended_ram: None,
            ram_loading: false,
            jvm_args_value: String::new(),
            options,
            theme_id: String::new(),
            update_channel: "prerelease".to_string(),
            update_status_key: "updater.status.idle",
            update_available_version: None,
            update_progress_percent: None,
            update_last_checked: None,
            update_error_check: false,
            update_actions_blocked: false,
            update_show_retry: false,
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
    pub on_close: Callback,
    pub on_tab: RefCallback2<usize, gpui::MouseDownEvent>,
    pub on_section: Callback1<usize>,
    pub on_bool: Callback2<&'static str, bool>,
    pub on_ram_step: Callback2<bool, f32>,
    pub on_env_add: Callback,
    pub on_env_remove: Callback1<u64>,
    pub on_save: Callback,
    pub on_jre_managed: Callback2<u8, bool>,
    pub on_jre_install: Callback1<u8>,
    pub on_jre_uninstall: Callback1<u8>,
    pub on_jre_detect: Callback,
    pub on_measure_section: Callback2<usize, f32>,
    pub on_interface_scale: Callback1<u32>,
    pub on_interface_density: Callback1<String>,
    pub on_interface_reset: Callback,
    pub on_ram_recommended: Callback,
    pub on_jvm_preset: Callback1<&'static str>,
    pub on_theme_select: Callback2<String, gpui::Point<gpui::Pixels>>,
    pub on_theme_delete: Callback2<String, gpui::Point<gpui::Pixels>>,
    pub on_theme_import: Callback,
    pub on_theme_export: Callback1<String>,
    pub on_update_channel: Callback1<String>,
    pub on_check_updates: Callback,
    pub on_install_update: Callback,
    pub storage: StorageHandlers,
    pub options: OptionsHandlers,
}

fn jre_vendor_options(vendors: &[String]) -> Vec<SelectOption> {
    let mut options = vec![
        SelectOption::new("auto", i18n::t("settings.java.providerAuto"))
            .subtitle(i18n::t("settings.java.providerAutoHint")),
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
                *tokens,
                SharedString::from(format!("env-key-{id}")),
                i18n::t("settings.java.envVarKeyPlaceholder"),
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
                *tokens,
                SharedString::from(format!("env-value-{id}")),
                i18n::t("settings.java.envVarValuePlaceholder"),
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
    let tabs = [
        i18n::t("settings.tabs.launcher"),
        i18n::t("settings.tabs.minecraft"),
        i18n::t("settings.tabs.personalize"),
        i18n::t("settings.tabs.java"),
    ];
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
                        .child(i18n::t("settings.title")),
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
                            this.opacity(0.5)
                                .cursor_not_allowed()
                                .child(i18n::t("settings.java.saving"))
                        })
                        .when(!saving, |this| {
                            this.cursor_pointer()
                                .hover(|style| style.bg(tokens.bg_item_active))
                                .on_mouse_down(
                                    gpui::MouseButton::Left,
                                    move |_event, window, cx| on_save(window, cx),
                                )
                                .child(i18n::t("settings.java.saveBtn"))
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

#[derive(Clone, Copy)]
struct AccordionContext<'a> {
    tokens: &'a Tokens,
    state: &'a SettingsState,
    handlers: &'a SettingsHandlers,
}

fn accordion(
    context: &AccordionContext<'_>,
    index: usize,
    icon: &'static str,
    title: impl Into<SharedString>,
    open: bool,
    content: impl FnOnce() -> AnyElement,
) -> AnyElement {
    let AccordionContext {
        tokens,
        state,
        handlers,
    } = *context;
    let on_section = handlers.on_section.clone();
    let on_measure_section = handlers.on_measure_section.clone();
    Collapsible::new(
        SharedString::from(format!("settings-section-{index}")),
        title,
    )
    .icon(icon)
    .open(open)
    .content_visible(open || state.animating_sections[index])
    .content_fixed(state.animating_sections[index])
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
        .mb(density_spacing(16.0))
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
    label: impl Into<SharedString>,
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

fn language_select_options(downloading: Option<&str>) -> Vec<SelectOption> {
    i18n::language_options()
        .into_iter()
        .map(|option| {
            let mut select_option = SelectOption::new(option.code.clone(), option.label);
            if let Some(percentage) = option.percentage {
                select_option = select_option.badge(i18n::format_percentage(percentage));
            }
            if downloading == Some(option.code.as_str()) {
                select_option = select_option.status(SelectStatus::Loading);
            } else if !option.downloaded {
                select_option = select_option.status(SelectStatus::Download);
            }
            select_option
        })
        .collect()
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

const JVM_PRESETS: [&str; 3] = ["vanilla", "recommended", "aikar"];
const JVM_PRESET_RECOMMENDED: &str = "-XX:+UseG1GC -XX:+UnlockExperimentalVMOptions -XX:G1NewSizePercent=20 -XX:G1ReservePercent=20 -XX:MaxGCPauseMillis=50 -XX:G1HeapRegionSize=32M";
const JVM_PRESET_AIKAR: &str = "-XX:+UseG1GC -XX:+ParallelRefProcEnabled -XX:MaxGCPauseMillis=200 -XX:+UnlockExperimentalVMOptions -XX:+DisableExplicitGC -XX:+AlwaysPreTouch -XX:G1NewSizePercent=30 -XX:G1MaxNewSizePercent=40 -XX:G1HeapRegionSize=8M -XX:G1ReservePercent=20 -XX:G1HeapWastePercent=5 -XX:G1MixedGCCountTarget=4 -XX:InitiatingHeapOccupancyPercent=15 -XX:G1MixedGCLiveThresholdPercent=90 -XX:G1RSetUpdatingPauseTimePercent=5 -XX:SurvivorRatio=32 -XX:+PerfDisableSharedMem -XX:MaxTenuringThreshold=1";

fn normalize_jvm_args(args: &str) -> String {
    args.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn detect_jvm_preset(args: &str) -> &'static str {
    let normalized = normalize_jvm_args(args);
    for preset in JVM_PRESETS {
        if normalized == normalize_jvm_args(jvm_preset_args(preset)) {
            return preset;
        }
    }
    "custom"
}

fn jvm_preset_args(preset: &str) -> &'static str {
    match preset {
        "recommended" => JVM_PRESET_RECOMMENDED,
        "aikar" => JVM_PRESET_AIKAR,
        _ => "",
    }
}

fn jvm_preset_meta(preset: &str) -> (String, String) {
    (
        i18n::t(&format!(
            "settings.minecraft.perf.jvmPresets.{preset}.title"
        )),
        i18n::t(&format!("settings.minecraft.perf.jvmPresets.{preset}.hint")),
    )
}

fn format_memory_gb(value: f32) -> String {
    let rounded = (value * 10.0).round() / 10.0;
    if (rounded - rounded.round()).abs() < 0.05 {
        format!("{:.0}", rounded)
    } else {
        format!("{:.1}", rounded)
    }
}

fn clamp_memory_gb(value: f32, min: f32, max: f32) -> f32 {
    ((value.clamp(min, max)) * 10.0).round() / 10.0
}

fn ram_selector(tokens: &Tokens, state: &SettingsState, handlers: &SettingsHandlers) -> AnyElement {
    let stepper = |is_max: bool, entity: Entity<TextInput>| {
        let minus = handlers.on_ram_step.clone();
        let plus = handlers.on_ram_step.clone();
        let hover = tokens.text_primary;
        let secondary = tokens.text_secondary;
        let minus_button = div()
            .id(("ram-minus", usize::from(is_max)))
            .px(px(14.0))
            .py(px(8.0))
            .text_size(px(17.6))
            .line_height(px(17.6))
            .font(tokens.font(gpui::FontWeight::BOLD))
            .text_color(secondary)
            .cursor_pointer()
            .hover(move |style| style.text_color(hover))
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                minus(is_max, -0.5, window, cx);
            })
            .child("−");
        let plus_button = div()
            .id(("ram-plus", usize::from(is_max)))
            .px(px(14.0))
            .py(px(8.0))
            .text_size(px(17.6))
            .line_height(px(17.6))
            .font(tokens.font(gpui::FontWeight::BOLD))
            .text_color(secondary)
            .cursor_pointer()
            .hover(move |style| style.text_color(hover))
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                plus(is_max, 0.5, window, cx);
            })
            .child("+");
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .min_w(px(0.0))
            .flex_1()
            .child(
                div()
                    .text_size(px(12.8))
                    .text_color(tokens.text_secondary)
                    .child(if is_max {
                        i18n::t("settings.minecraft.maxRam")
                    } else {
                        i18n::t("settings.minecraft.minRam")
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
                    .child(minus_button)
                    .child(div().flex_1().min_w(px(0.0)).child(entity))
                    .child(plus_button),
            )
            .into_any_element()
    };

    let max_gb = state.memory_max_value;
    let recommended = state.recommended_ram;
    let total_gb = recommended.map(|ram| ram.total_gb);
    let usage_percent = total_gb
        .filter(|total| *total > 0)
        .map(|total| ((max_gb / total as f32) * 100.0).round().clamp(0.0, 100.0))
        .unwrap_or(0.0);
    let warning = recommended.and_then(|ram| {
        if max_gb >= ram.total_gb.saturating_sub(1) as f32 {
            Some(i18n::t_params(
                "settings.minecraft.perf.ramTooHigh",
                &[("total", &ram.total_gb.to_string())],
            ))
        } else if max_gb < 1.0 {
            Some(i18n::t("settings.minecraft.perf.ramTooLow"))
        } else {
            None
        }
    });
    let bar_color = if warning.is_some() {
        tokens.warning
    } else {
        tokens.accent
    };

    let recommended_on_click = handlers.on_ram_recommended.clone();
    let recommended_disabled = state.ram_loading || recommended.is_none();
    let recommended_text_color = tokens.accent;
    let recommended_hover_bg = tokens.accent_rgb.with_alpha(0.15);
    let recommended_border = tokens.accent_rgb.with_alpha(0.3);
    let mut recommended_button = div()
        .id("ram-recommended")
        .px(px(12.0))
        .py(px(6.0))
        .rounded(tokens.radius_sm)
        .border_1()
        .border_color(recommended_border)
        .bg(tokens.accent_rgb.with_alpha(0.08))
        .text_size(px(12.48))
        .font(tokens.font(gpui::FontWeight(600.0)))
        .text_color(recommended_text_color)
        .child(i18n::t("settings.minecraft.recommendedRamButton"));
    if recommended_disabled {
        recommended_button = recommended_button
            .opacity(tokens.disabled_opacity)
            .cursor_not_allowed();
    } else {
        recommended_button = recommended_button
            .cursor_pointer()
            .hover(move |style| style.bg(recommended_hover_bg))
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                recommended_on_click(window, cx);
            });
    }
    let recommended_hint = if state.ram_loading {
        i18n::t("settings.minecraft.loadingRecommendedRam")
    } else if let Some(ram) = recommended {
        i18n::t_params(
            "settings.minecraft.recommendedRamHint",
            &[
                ("min", &ram.min_gb.to_string()),
                ("max", &ram.max_gb.to_string()),
                ("total", &ram.total_gb.to_string()),
            ],
        )
    } else {
        String::new()
    };

    let mut summary = div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .my(px(2.0))
        .child(
            div()
                .flex()
                .items_baseline()
                .justify_between()
                .gap(px(10.0))
                .text_size(px(11.84))
                .text_color(tokens.text_secondary)
                .child(i18n::t("settings.minecraft.perf.ramUsage"))
                .when_some(total_gb, |this, total| {
                    this.child(
                        div()
                            .text_size(px(11.2))
                            .text_color(tokens.text_muted)
                            .child(i18n::t_params(
                                "settings.minecraft.perf.ramTotal",
                                &[("total", &total.to_string())],
                            )),
                    )
                }),
        )
        .child(
            div()
                .h(px(6.0))
                .w_full()
                .overflow_hidden()
                .rounded(tokens.radius_sm)
                .bg(tokens.bg_input)
                .child(
                    div()
                        .h_full()
                        .w(relative(usage_percent / 100.0))
                        .rounded(tokens.radius_sm)
                        .bg(bar_color),
                ),
        );
    summary = summary.child(
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(4.0))
            .mt(px(4.0))
            .child(recommended_button)
            .when(!recommended_hint.is_empty(), |this| {
                this.child(
                    div()
                        .text_size(px(11.2))
                        .text_color(tokens.text_muted)
                        .child(recommended_hint),
                )
            }),
    );
    if let Some(warning) = warning.as_ref() {
        summary = summary.child(
            div()
                .mt(px(2.0))
                .text_size(px(12.0))
                .line_height(px(18.0))
                .text_color(tokens.warning)
                .child(warning.clone()),
        );
    } else {
        summary = summary.child(
            div()
                .mt(px(2.0))
                .text_size(px(12.0))
                .line_height(px(18.0))
                .text_color(tokens.text_muted)
                .child(i18n::t("settings.minecraft.ramHint")),
        );
    }

    let active_preset = detect_jvm_preset(&state.jvm_args_value);
    let preset_cards = JVM_PRESETS.into_iter().map(|preset| {
        let (title, hint) = jvm_preset_meta(preset);
        let active = active_preset == preset;
        let handler = handlers.on_jvm_preset.clone();
        let hover_border = tokens.text_muted;
        let hover_text = tokens.text_primary;
        let mut card_el = div()
            .id(SharedString::from(format!("jvm-preset-{preset}")))
            .flex()
            .flex_col()
            .items_start()
            .gap(px(4.0))
            .w_full()
            .min_h(px(78.0))
            .px(px(12.0))
            .py(px(10.0))
            .rounded(tokens.radius_sm)
            .border_1()
            .border_color(if active { tokens.accent } else { tokens.border })
            .bg(if active {
                tokens.surface_selected
            } else {
                tokens.bg_input
            })
            .text_color(if active {
                tokens.text_primary
            } else {
                tokens.text_secondary
            })
            .child(
                div()
                    .text_size(px(12.8))
                    .font(tokens.font(gpui::FontWeight::BOLD))
                    .child(title),
            )
            .child(
                div()
                    .text_size(px(11.04))
                    .line_height(px(15.5))
                    .text_color(tokens.text_muted)
                    .child(hint),
            );
        if active {
            card_el = card_el.shadow(vec![tokens.shadow_sm.to_box_shadow()]);
        } else {
            card_el = card_el
                .cursor_pointer()
                .hover(move |style| style.border_color(hover_border).text_color(hover_text));
        }
        card_el = card_el
            .cursor_pointer()
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                handler(preset, window, cx);
            });
        card_el.into_any_element()
    });

    div()
        .flex()
        .flex_col()
        .child(
            div()
                .grid()
                .grid_cols(2)
                .gap(px(15.0))
                .w_full()
                .mb(px(15.0))
                .child(stepper(false, state.memory_min.clone()))
                .child(stepper(true, state.memory_max.clone())),
        )
        .child(summary)
        .child(
            div()
                .flex()
                .flex_col()
                .mt(px(18.0))
                .pt(px(16.0))
                .border_t_1()
                .border_color(tokens.border)
                .child(
                    div()
                        .mb(px(4.0))
                        .text_size(px(10.88))
                        .font(tokens.font(gpui::FontWeight::BOLD))
                        .text_color(tokens.text_muted)
                        .child(i18n::t("settings.minecraft.perf.jvmPresetsTitle")),
                )
                .child(
                    div()
                        .mb(px(10.0))
                        .text_size(px(11.52))
                        .line_height(px(16.7))
                        .text_color(tokens.text_muted)
                        .child(i18n::t("settings.minecraft.perf.jvmPresetsHint")),
                )
                .child(div().flex().flex_col().gap(px(8.0)).children(preset_cards))
                .when(active_preset == "custom", |this| {
                    this.child(
                        div()
                            .mt(px(8.0))
                            .text_size(px(11.52))
                            .text_color(tokens.text_muted)
                            .child(i18n::t("settings.minecraft.perf.jvmCustom")),
                    )
                }),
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
    let accordion_context = AccordionContext {
        tokens,
        state,
        handlers,
    };
    section_group(
        tokens,
        vec![
            accordion(
                &accordion_context,
                0,
                "icons/nav/sliders.svg",
                i18n::t("settings.launcher.generalTitle"),
                state.sections[0],
                || {
                    div()
                        .flex()
                        .flex_col()
                        .child(select_control(state.language.clone()))
                        .child(checkbox_row(
                            tokens,
                            state,
                            handlers,
                            "discord_presence",
                            "Presencia de Discord",
                            true,
                        ))
                        .child(checkbox_row(
                            tokens,
                            state,
                            handlers,
                            "hide_on_launch",
                            "Ocultar el launcher al jugar",
                            false,
                        ))
                        .child(checkbox_row(
                            tokens,
                            state,
                            handlers,
                            "open_console_on_launch",
                            "Abrir la consola al iniciar instancias",
                            false,
                        ))
                        .into_any_element()
                },
            ),
            accordion(
                &accordion_context,
                1,
                "icons/instance/database.svg",
                i18n::t("settings.storage.title"),
                state.sections[1],
                || settings_storage::render(tokens, &state.storage, &handlers.storage),
            ),
            accordion(
                &accordion_context,
                2,
                "icons/nav/pencil.svg",
                i18n::t("settings.launcher.themes"),
                state.sections[2],
                || {
                    settings_theme::render(
                        tokens,
                        &state.theme_id,
                        handlers.on_theme_select.clone(),
                        handlers.on_theme_delete.clone(),
                        handlers.on_theme_import.clone(),
                        handlers.on_theme_export.clone(),
                    )
                },
            ),
            accordion(
                &accordion_context,
                4,
                "icons/ui/download.svg",
                i18n::t("settings.launcher.updatesTitle"),
                state.sections[4],
                || {
                    let channel_option = |value: &'static str, label: String| {
                        let active = state.update_channel == value;
                        let handler = handlers.on_update_channel.clone();
                        div()
                            .id(SharedString::from(format!("update-channel-{value}")))
                            .px(px(10.0))
                            .py(px(4.0))
                            .rounded(tokens.radius_sm)
                            .text_size(px(11.2))
                            .font(tokens.font(gpui::FontWeight::BOLD))
                            .when(active, |this| {
                                this.bg(tokens.accent).text_color(tokens.accent_text)
                            })
                            .when(!active, |this| {
                                this.text_color(tokens.text_muted).cursor_pointer()
                            })
                            .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                                handler(value.to_string(), window, cx);
                            })
                            .child(label)
                    };
                    let version_col = |label: String, value: String, accent: bool| {
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(5.0))
                            .min_w(px(0.0))
                            .child(
                                div()
                                    .text_size(px(11.2))
                                    .text_color(tokens.text_secondary)
                                    .child(label),
                            )
                            .child(
                                div()
                                    .text_size(px(13.6))
                                    .font(tokens.font(gpui::FontWeight::BOLD))
                                    .when(accent, |this| this.text_color(tokens.accent))
                                    .when(!accent, |this| this.text_color(tokens.text_primary))
                                    .child(value),
                            )
                    };
                    let mut status_text = i18n::t(state.update_status_key);
                    if let Some(percent) = state.update_progress_percent {
                        status_text = format!("{status_text} · {percent}%");
                    }
                    let available = state.update_available_version.clone();
                    let primary_action = if available.is_some() {
                        handlers.on_install_update.clone()
                    } else {
                        handlers.on_check_updates.clone()
                    };
                    let primary_label = if available.is_some()
                        || state.update_status_key == "updater.status.checking"
                        || state.update_error_check
                    {
                        i18n::t("updater.view")
                    } else {
                        i18n::t("updater.check")
                    };
                    let mut card = div()
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .p(px(14.0))
                        .rounded(tokens.radius_sm)
                        .border_1()
                        .border_color(tokens.border)
                        .bg(tokens.bg_card)
                        .child(checkbox_row(
                            tokens,
                            state,
                            handlers,
                            "auto_updates",
                            "Buscar actualizaciones al iniciar",
                            true,
                        ))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(px(12.6))
                                        .text_color(tokens.text_secondary)
                                        .child(i18n::t("updater.channel.label")),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .gap(px(2.0))
                                        .p(px(2.0))
                                        .rounded(tokens.radius_sm)
                                        .border_1()
                                        .border_color(tokens.border)
                                        .bg(tokens.bg_input)
                                        .child(channel_option(
                                            "stable",
                                            i18n::t("updater.channel.stable"),
                                        ))
                                        .child(channel_option(
                                            "prerelease",
                                            i18n::t("updater.channel.prerelease"),
                                        )),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(20.0))
                                .child(version_col(
                                    i18n::t("settings.launcher.currentVersion"),
                                    format!("v{}", env!("CARGO_PKG_VERSION")),
                                    false,
                                ))
                                .when_some(available.clone(), |this, version| {
                                    this.child(version_col(
                                        i18n::t("settings.launcher.available"),
                                        format!("v{version}"),
                                        true,
                                    ))
                                }),
                        )
                        .child(
                            div()
                                .text_size(px(11.9))
                                .text_color(tokens.text_secondary)
                                .child(status_text),
                        );
                    if let Some(last_checked) = state.update_last_checked
                        && let Some(moment) = chrono::DateTime::from_timestamp(last_checked, 0)
                    {
                        card = card.child(
                            div()
                                .text_size(px(11.2))
                                .text_color(tokens.text_secondary)
                                .child(i18n::t_params(
                                    "updater.lastChecked",
                                    &[("date", &moment.format("%d/%m/%Y %H:%M").to_string())],
                                )),
                        );
                    }
                    if state.update_error_check {
                        card = card.child(
                            div()
                                .text_size(px(11.2))
                                .text_color(tokens.error)
                                .child(i18n::t("updater.errors.check")),
                        );
                    }
                    let mut buttons = div().flex().gap(px(8.0)).child(
                        div()
                            .id("update-primary-btn")
                            .px(px(12.0))
                            .py(px(8.0))
                            .rounded(tokens.radius_sm)
                            .border_1()
                            .border_color(tokens.border)
                            .bg(tokens.bg_input)
                            .text_size(px(12.6))
                            .font(tokens.font(gpui::FontWeight::BOLD))
                            .text_color(tokens.text_primary)
                            .when(state.update_actions_blocked, |this| {
                                this.opacity(0.5).cursor_default()
                            })
                            .when(!state.update_actions_blocked, |this| this.cursor_pointer())
                            .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                                primary_action(window, cx);
                            })
                            .child(primary_label),
                    );
                    if state.update_show_retry {
                        let handler = handlers.on_check_updates.clone();
                        buttons = buttons.child(
                            div()
                                .id("update-check-again-btn")
                                .px(px(12.0))
                                .py(px(8.0))
                                .rounded(tokens.radius_sm)
                                .border_1()
                                .border_color(tokens.border)
                                .bg(tokens.bg_input)
                                .text_size(px(12.6))
                                .font(tokens.font(gpui::FontWeight::BOLD))
                                .text_color(tokens.text_primary)
                                .when(state.update_actions_blocked, |this| {
                                    this.opacity(0.5).cursor_default()
                                })
                                .when(!state.update_actions_blocked, |this| this.cursor_pointer())
                                .on_mouse_down(
                                    gpui::MouseButton::Left,
                                    move |_event, window, cx| {
                                        handler(window, cx);
                                    },
                                )
                                .child(i18n::t("updater.checkAgain")),
                        );
                    }
                    card.child(buttons).into_any_element()
                },
            ),
            accordion(
                &accordion_context,
                5,
                "icons/brand/cubic.svg",
                i18n::t("settings.about.title"),
                state.sections[5],
                || about_content(tokens),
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
                .child(i18n::t("settings.about.description")),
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
                .child(i18n::t("settings.about.creditMadeBy"))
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
                .child(i18n::t("settings.about.creditAnd"))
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
                .child(i18n::t("settings.about.creditSuffix")),
        )
        .child(
            div()
                .max_w(px(280.0))
                .text_size(px(10.4))
                .text_color(tokens.text_muted)
                .child(i18n::t("settings.about.forkNotice")),
        )
        .into_any_element()
}

fn minecraft_tab(
    tokens: &Tokens,
    state: &SettingsState,
    handlers: &SettingsHandlers,
) -> AnyElement {
    let accordion_context = AccordionContext {
        tokens,
        state,
        handlers,
    };
    section_group(
        tokens,
        vec![
            accordion(
                &accordion_context,
                6,
                "icons/instance/database.svg",
                i18n::t("settings.minecraft.perfTitle"),
                state.sections[6],
                || ram_selector(tokens, state, handlers),
            ),
            accordion(
                &accordion_context,
                7,
                "icons/instance/check-square.svg",
                i18n::t("settings.minecraft.optionsTitle"),
                state.sections[7],
                || {
                    div()
                        .flex()
                        .flex_col()
                        .child(checkbox_row(
                            tokens,
                            state,
                            handlers,
                            "show_snapshots",
                            "Mostrar versiones Snapshots",
                            false,
                        ))
                        .child(checkbox_row(
                            tokens,
                            state,
                            handlers,
                            "show_alpha",
                            "Mostrar versiones Alpha",
                            false,
                        ))
                        .child(checkbox_row(
                            tokens,
                            state,
                            handlers,
                            "show_unstable_loaders",
                            "Mostrar versiones inestables de los loaders",
                            false,
                        ))
                        .into_any_element()
                },
            ),
            accordion(
                &accordion_context,
                8,
                "icons/ui/download.svg",
                i18n::t("settings.minecraft.downloadProviderTitle"),
                state.sections[8],
                || {
                    div()
                        .flex()
                        .flex_col()
                        .child(select_control(state.provider.clone()))
                        .into_any_element()
                },
            ),
            accordion(
                &accordion_context,
                9,
                "icons/instance/terminal.svg",
                i18n::t("settings.minecraft.consoleTitle"),
                state.sections[9],
                || {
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
                    .into_any_element()
                },
            ),
            accordion(
                &accordion_context,
                10,
                "icons/instance/check-square.svg",
                i18n::t("optionsProfiles.title"),
                state.sections[10],
                || settings_options::render(tokens, &state.options, &handlers.options),
            ),
        ],
    )
}

fn interface_settings_content(
    tokens: &Tokens,
    state: &SettingsState,
    handlers: &SettingsHandlers,
) -> AnyElement {
    let prefs = state.interface_prefs.borrow().clone();
    let scale_handler: RefCallback2<SharedString, gpui::ClickEvent> = {
        let handler = handlers.on_interface_scale.clone();
        Rc::new(move |value, _event, window, cx| {
            if let Ok(scale) = value.parse::<u32>() {
                handler(scale, window, cx);
            }
        })
    };
    let density_handler: RefCallback2<SharedString, gpui::ClickEvent> = {
        let handler = handlers.on_interface_density.clone();
        Rc::new(move |value, _event, window, cx| {
            handler(value.to_string(), window, cx);
        })
    };
    let scale_options = INTERFACE_SCALES
        .into_iter()
        .map(|scale| SegmentedOption::new(scale.to_string(), format!("{scale} %")))
        .collect();
    let density_options = INTERFACE_DENSITIES
        .into_iter()
        .map(|density| {
            let label = match density {
                "compact" => i18n::t("settings.interface.densities.compact"),
                "comfortable" => i18n::t("settings.interface.densities.comfortable"),
                _ => i18n::t("settings.interface.densities.theme"),
            };
            SegmentedOption::new(density, label)
        })
        .collect();
    let field_label = |label: String| {
        div()
            .mb(px(8.0))
            .text_size(px(11.2))
            .text_color(tokens.text_secondary)
            .child(label)
    };
    let field_hint = |hint: String| {
        div()
            .mt(px(6.0))
            .text_size(px(10.5))
            .line_height(relative(1.5))
            .text_color(tokens.text_muted)
            .whitespace_normal()
            .child(hint)
    };
    let reset = handlers.on_interface_reset.clone();
    div()
        .flex()
        .flex_col()
        .gap(density_spacing(14.0))
        .pt(px(10.0))
        .child(
            div()
                .flex()
                .flex_col()
                .min_w(px(0.0))
                .child(field_label(i18n::t("settings.interface.scale")))
                .child(
                    SegmentedControl::new(
                        "interface-scale",
                        prefs.scale.to_string(),
                        scale_options,
                    )
                    .on_change(move |value, event, window, cx| {
                        scale_handler(value, event, window, cx)
                    })
                    .render(tokens),
                )
                .child(field_hint(i18n::t("settings.interface.scaleHint"))),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .min_w(px(0.0))
                .child(field_label(i18n::t("settings.interface.density")))
                .child(
                    SegmentedControl::new(
                        "interface-density",
                        prefs.density.clone(),
                        density_options,
                    )
                    .on_change(move |value, event, window, cx| {
                        density_handler(value, event, window, cx)
                    })
                    .render(tokens),
                )
                .child(field_hint(i18n::t("settings.interface.densityHint"))),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .min_w(px(0.0))
                .child(field_label(i18n::t("settings.interface.font")))
                .child(
                    div()
                        .w_full()
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(state.font_select.clone()),
                )
                .child(field_hint(i18n::t("settings.interface.fontHint"))),
        )
        .child(
            div()
                .pt(px(12.0))
                .border_t_1()
                .border_color(tokens.border)
                .child(
                    div()
                        .id("interface-reset")
                        .px(px(12.0))
                        .py(px(6.0))
                        .rounded(tokens.radius_sm)
                        .border_1()
                        .border_color(tokens.border)
                        .bg(tokens.bg_input)
                        .text_size(px(9.8))
                        .font(tokens.font(tokens.font_weight_medium))
                        .text_color(tokens.text_secondary)
                        .cursor_pointer()
                        .hover(|style| {
                            style
                                .text_color(tokens.text_primary)
                                .border_color(tokens.text_muted)
                        })
                        .on_mouse_down(gpui::MouseButton::Left, move |_event, window, cx| {
                            cx.stop_propagation();
                            reset(window, cx);
                        })
                        .child(i18n::t("settings.interface.reset")),
                ),
        )
        .into_any_element()
}

fn personalize_tab(
    tokens: &Tokens,
    state: &SettingsState,
    handlers: &SettingsHandlers,
) -> AnyElement {
    let accordion_context = AccordionContext {
        tokens,
        state,
        handlers,
    };
    section_group(
        tokens,
        vec![accordion(
            &accordion_context,
            11,
            "icons/ui/interface.svg",
            i18n::t("settings.interface.title"),
            state.sections[11],
            || interface_settings_content(tokens, state, handlers),
        )],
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
            .child(i18n::t("settings.java.envVars")),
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
            .child(format!("+ {}", i18n::t("settings.java.envVarsAdd"))),
    );

    div()
        .flex()
        .flex_col()
        .child(
            div()
                .mb(px(6.0))
                .text_size(px(11.2))
                .text_color(tokens.text_secondary)
                .child(i18n::t("settings.java.jvmArgs")),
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
                              label: SharedString,
                              active: bool,
                              handler: Callback2<u8, bool>,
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
                    i18n::t("settings.java.managed").into(),
                    managed,
                    managed_handler,
                    true,
                ))
                .child(toggle_button(
                    ("jre-external", version_index),
                    i18n::t("settings.java.external").into(),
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
                let mut version_text = i18n::t_params(
                    "settings.java.installedVersion",
                    &[("version", status.java_version.as_deref().unwrap_or("?"))],
                );
                if let Some(vendor_id) = status.vendor.as_deref() {
                    let vendor_name = vendor_label(vendor_id);
                    version_text.push_str(" · ");
                    version_text.push_str(&i18n::t_params(
                        "settings.java.installedVendor",
                        &[("vendor", &vendor_name)],
                    ));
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
                        .child(i18n::t("settings.java.uninstalling"))
                    })
                    .when(!uninstalling, |this| {
                        this.child(i18n::t("settings.java.uninstall"))
                    });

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
                                .child(i18n::t("settings.java.java4shellWarning")),
                        )
                    })
                    .when(vendor_mismatch, |this| {
                        this.child(
                            div()
                                .mt(px(6.0))
                                .text_size(px(12.0))
                                .text_color(tokens.text_muted)
                                .child({
                                    let vendor_name = vendor_label(vendor);
                                    i18n::t_params(
                                        "settings.java.providerMismatch",
                                        &[("vendor", &vendor_name)],
                                    )
                                }),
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
                        .child(i18n::t("settings.java.installing"))
                    })
                    .when(!installing, |this| {
                        this.child(i18n::t("settings.java.install"))
                    });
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
                            .child(i18n::t("settings.java.notInstalled")),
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
                    .child(i18n::t_params(
                        "settings.java.javaPath",
                        &[("version", &version.to_string())],
                    )),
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
    let accordion_context = AccordionContext {
        tokens,
        state,
        handlers,
    };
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
                &accordion_context,
                13,
                "icons/instance/terminal.svg",
                i18n::t("settings.java.runtimesTitle"),
                state.sections[13],
                || {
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
                                    .when(detecting, |this| this.opacity(0.5).cursor_not_allowed())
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
                                    .child(i18n::t("settings.java.detectPathsBtn")),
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
                    .into_any_element()
                },
            ),
            accordion(
                &accordion_context,
                14,
                "icons/nav/settings.svg",
                i18n::t("settings.advanced"),
                state.sections[14],
                || advanced_content(tokens, state, handlers),
            ),
        ],
    )
}

enum InstancesMoveKind {
    Change(PathBuf),
    Reset,
}

enum SharedOp {
    Change(PathBuf),
    Reset,
    Purge,
}

type CloseCallback = CallbackSlot;
type LanguageCallback = CallbackSlot1<String>;
type ThemeCallback = CallbackSlot2<String, gpui::Point<gpui::Pixels>>;

#[derive(Clone, Default)]
pub struct UpdateCardSnapshot {
    pub channel: String,
    pub status_key: &'static str,
    pub available_version: Option<String>,
    pub progress_percent: Option<u64>,
    pub last_checked: Option<i64>,
    pub error_check: bool,
    pub actions_blocked: bool,
    pub show_retry: bool,
}

pub struct SettingsView {
    tokens: Tokens,
    state: SettingsState,
    version: String,
    on_close: CloseCallback,
    on_instances_dir_changed: Option<AppCallback>,
    on_theme_change: ThemeCallback,
    on_language_change: LanguageCallback,
    on_update_channel: CallbackSlot1<String>,
    on_update_check: CallbackSlot,
    on_update_install: CallbackSlot,
    handlers: SettingsHandlers,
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
        let weak_view = cx.weak_entity();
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

        let close_callback: CloseCallback = Rc::new(RefCell::new(None));
        let language_callback: LanguageCallback = Rc::new(RefCell::new(None));
        let theme_callback: ThemeCallback = Rc::new(RefCell::new(None));
        let update_channel_callback: CallbackSlot1<String> = Rc::new(RefCell::new(None));
        let update_check_callback: CallbackSlot = Rc::new(RefCell::new(None));
        let update_install_callback: CallbackSlot = Rc::new(RefCell::new(None));
        let language_value = get_str("language", "es");
        let language = {
            let callback = language_callback.clone();
            cx.new(|cx| {
                Select::new(
                    cx,
                    tokens,
                    "settings-language",
                    language_value,
                    language_select_options(None),
                )
                .label(i18n::t("settings.launcher.language"))
                .on_change(move |value, window, cx| {
                    save_setting_value("language", serde_json::Value::String(value.to_string()));
                    let value = value.to_string();
                    let callback = callback.clone();
                    window.defer(cx, move |window, cx| {
                        if let Some(callback) = callback.borrow().as_ref() {
                            callback(value.clone(), window, cx);
                        }
                    });
                })
            })
        };
        let theme_value = get_str("theme", "dark");
        let theme_id_value = theme_value.clone();
        let theme = cx.new(|cx| {
            Select::new(
                cx,
                tokens,
                "settings-theme",
                theme_value,
                vec![
                    SelectOption::new("dark", i18n::t("themes.builtin.dark")),
                    SelectOption::new("light", i18n::t("themes.builtin.light")),
                    SelectOption::new("lima", i18n::t("themes.builtin.lima")),
                    SelectOption::new("navidad", i18n::t("themes.builtin.navidad")),
                ],
            )
            .label(i18n::t("settings.launcher.themeLabel"))
            .on_change(|value, _window, _cx| {
                save_setting_value("theme", serde_json::Value::String(value.to_string()));
            })
        });
        let provider_value = get_str("download_provider", "official");
        let provider = cx.new(|cx| {
            Select::new(
                cx,
                tokens,
                "settings-download-provider",
                provider_value,
                vec![
                    SelectOption::new(
                        "official",
                        i18n::t("settings.minecraft.downloadProviderOfficial"),
                    )
                    .subtitle(i18n::t("settings.minecraft.downloadProviderOfficialHint")),
                    SelectOption::new(
                        "bmclapi",
                        i18n::t("settings.minecraft.downloadProviderBmclapi"),
                    )
                    .subtitle(i18n::t("settings.minecraft.downloadProviderBmclapiHint")),
                ],
            )
            .label(i18n::t("settings.minecraft.downloadProviderLabel"))
            .compact(true)
            .on_change(|value, _window, _cx| {
                aqua::set_download_provider(aqua::DownloadProvider::from_id(value.as_ref()));
                save_setting_value(
                    "download_provider",
                    serde_json::Value::String(value.to_string()),
                );
            })
        });
        let memory_min = {
            let weak = weak_view.clone();
            cx.new(|cx| {
                TextInput::new(
                    cx,
                    tokens,
                    "settings-memory-min",
                    "1",
                    format_memory_gb(min_gb),
                )
                .bare()
                .align_center()
                .on_change(move |value, _window, cx| {
                    weak.update(cx, |view, cx| view.memory_input(false, value, cx))
                        .ok();
                })
            })
        };
        let memory_max = {
            let weak = weak_view.clone();
            cx.new(|cx| {
                TextInput::new(
                    cx,
                    tokens,
                    "settings-memory-max",
                    "2",
                    format_memory_gb(max_gb),
                )
                .bare()
                .align_center()
                .on_change(move |value, _window, cx| {
                    weak.update(cx, |view, cx| view.memory_input(true, value, cx))
                        .ok();
                })
            })
        };
        let console_limit_input = cx.new(|cx| {
            TextInput::new(
                cx,
                tokens,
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
        let jvm_args_state_value = jvm_args_value.clone();
        let jvm_args = {
            let weak = weak_view.clone();
            cx.new(|cx| {
                TextArea::new(
                    cx,
                    tokens,
                    "settings-jvm-args",
                    "-Xmx2G -Xms1G ...",
                    jvm_args_value,
                )
                .on_change(move |value, _window, cx| {
                    save_setting_value("jvm_args", serde_json::Value::String(value.to_string()));
                    weak.update(cx, |view, cx| {
                        view.state.jvm_args_value = value.to_string();
                        cx.notify();
                    })
                    .ok();
                })
            })
        };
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
                .get(format!("jre{version}_managed"))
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
                    tokens,
                    SharedString::from(format!("settings-jre-path-{version}")),
                    i18n::t("settings.java.javaPathPlaceholder"),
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
                    tokens,
                    SharedString::from(format!("settings-jre-vendor-{version}")),
                    vendor_value,
                    jre_vendor_options(&default_vendors),
                )
                .label(i18n::t("settings.java.provider"))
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

        let interface_prefs = Rc::new(RefCell::new(InterfacePreferences::from_document(doc)));
        let initial_font = interface_prefs.borrow().font.clone();
        let font_options = {
            let mut options = vec![SelectOption::new(
                FONT_THEME,
                i18n::t("settings.interface.fonts.theme"),
            )];
            for family in PROJECT_FONTS {
                options.push(SelectOption::new(family, family));
            }
            options
        };
        let font_prefs = interface_prefs.clone();
        let font_weak_view = weak_view.clone();
        let font_select = cx.new(|cx| {
            Select::new(cx, tokens, "interface-font", initial_font, font_options)
                .label(i18n::t("settings.interface.font"))
                .trigger_font_size(px(11.9))
                .on_change(move |value, _window, cx| {
                    font_prefs.borrow_mut().font = value.to_string();
                    let prefs = font_prefs.borrow().clone();
                    prefs.apply_appearance();
                    prefs.save();
                    cx.refresh_windows();
                    font_weak_view.update(cx, |_view, cx| cx.notify()).ok();
                })
        });

        let options_callbacks = Rc::new(OptionsCallbacks {
            on_key_value: {
                let weak = weak_view.clone();
                Rc::new(move |key, value, _window, cx| {
                    weak.update(cx, |view, cx| view.options_set_option(key, value, cx))
                        .ok();
                })
            },
            on_search: {
                let weak = weak_view.clone();
                Rc::new(move |value, _window, cx| {
                    weak.update(cx, |view, cx| {
                        view.state.options.search_text = value;
                        cx.notify();
                    })
                    .ok();
                })
            },
            on_name: {
                let weak = weak_view.clone();
                Rc::new(move |value, _window, cx| {
                    weak.update(cx, |view, cx| {
                        if let Some(editor) = view.state.options.editing.as_mut() {
                            editor.name = value;
                        }
                        cx.notify();
                    })
                    .ok();
                })
            },
            on_content: {
                let weak = weak_view.clone();
                Rc::new(move |value, _window, cx| {
                    weak.update(cx, |view, cx| {
                        if let Some(editor) = view.state.options.editing.as_mut() {
                            editor.content = value;
                        }
                        cx.notify();
                    })
                    .ok();
                })
            },
        });
        let options_entities = settings_options::build_entities(cx, &tokens, options_callbacks);
        let options_state = OptionsProfilesState {
            profiles: Vec::new(),
            loaded: false,
            loading: false,
            busy: false,
            notice: String::new(),
            error: String::new(),
            editing: None,
            search_text: String::new(),
            entities: options_entities,
        };

        let mut state = SettingsState::new(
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
            interface_prefs,
            font_select,
            options_state,
        );
        state.memory_min_value = min_gb;
        state.memory_max_value = max_gb;
        state.jvm_args_value = jvm_args_state_value;
        state.theme_id = theme_id_value;
        if let Some(saved) = doc
            .get("settings_sections")
            .and_then(serde_json::Value::as_array)
        {
            for (index, value) in saved.iter().enumerate().take(SECTION_COUNT) {
                if let Some(open) = value.as_bool() {
                    state.sections[index] = open;
                }
            }
        }
        state.update_channel = {
            let channel = get_str("update_channel", "prerelease");
            if channel == "stable" || channel == "prerelease" {
                channel
            } else {
                "prerelease".to_string()
            }
        };
        state.update_last_checked = doc
            .get("update_last_check")
            .and_then(serde_json::Value::as_i64);
        let handlers = Self::build_handlers(
            weak_view,
            close_callback.clone(),
            theme_callback.clone(),
            state.interface_prefs.clone(),
            update_channel_callback.clone(),
            update_check_callback.clone(),
            update_install_callback.clone(),
        );
        let view = Self {
            tokens,
            state,
            version,
            on_close: close_callback,
            on_instances_dir_changed: None,
            on_theme_change: theme_callback,
            on_language_change: language_callback,
            on_update_channel: update_channel_callback,
            on_update_check: update_check_callback,
            on_update_install: update_install_callback,
            handlers,
        };
        let handle = tasks::spawn(async { i18n::fetch_locale_progress().await });
        cx.spawn(async move |this, cx| {
            if handle.await.unwrap_or(false) {
                let _ = this.update(cx, |view, cx| view.refresh_language_options(cx));
            }
        })
        .detach();
        view
    }

    pub fn set_on_close(&mut self, handler: Callback) {
        *self.on_close.borrow_mut() = Some(handler);
    }

    pub fn set_on_instances_dir_changed(&mut self, handler: AppCallback) {
        self.on_instances_dir_changed = Some(handler);
    }

    pub fn set_theme_id(&mut self, id: String, cx: &mut gpui::Context<Self>) {
        self.state.theme_id = id;
        cx.notify();
    }

    pub fn set_on_theme_change(&mut self, handler: Callback2<String, gpui::Point<gpui::Pixels>>) {
        *self.on_theme_change.borrow_mut() = Some(handler);
    }

    pub fn set_on_language_change(&mut self, handler: Callback1<String>) {
        *self.on_language_change.borrow_mut() = Some(handler);
    }

    pub fn set_on_update_channel(&mut self, handler: Callback1<String>) {
        *self.on_update_channel.borrow_mut() = Some(handler);
    }

    pub fn set_on_update_check(&mut self, handler: Callback) {
        *self.on_update_check.borrow_mut() = Some(handler);
    }

    pub fn set_on_update_install(&mut self, handler: Callback) {
        *self.on_update_install.borrow_mut() = Some(handler);
    }

    pub fn set_update_snapshot(
        &mut self,
        snapshot: UpdateCardSnapshot,
        cx: &mut gpui::Context<Self>,
    ) {
        self.state.update_channel = snapshot.channel;
        self.state.update_status_key = snapshot.status_key;
        self.state.update_available_version = snapshot.available_version;
        self.state.update_progress_percent = snapshot.progress_percent;
        self.state.update_last_checked = snapshot.last_checked;
        self.state.update_error_check = snapshot.error_check;
        self.state.update_actions_blocked = snapshot.actions_blocked;
        self.state.update_show_retry = snapshot.show_retry;
        cx.notify();
    }

    pub fn set_language_downloading(&mut self, code: Option<String>, cx: &mut gpui::Context<Self>) {
        self.state.language_downloading = code;
        self.refresh_language_options(cx);
    }

    pub fn refresh_language_options(&mut self, cx: &mut gpui::Context<Self>) {
        let language_options = language_select_options(self.state.language_downloading.as_deref());
        let current = i18n::current_language();
        self.state.language.update(cx, |select, cx| {
            select.set_label(i18n::t("settings.launcher.language"), cx);
            select.set_options(language_options, cx);
            select.set_value(current, cx);
        });
        let provider_options = vec![
            SelectOption::new(
                "official",
                i18n::t("settings.minecraft.downloadProviderOfficial"),
            )
            .subtitle(i18n::t("settings.minecraft.downloadProviderOfficialHint")),
            SelectOption::new(
                "bmclapi",
                i18n::t("settings.minecraft.downloadProviderBmclapi"),
            )
            .subtitle(i18n::t("settings.minecraft.downloadProviderBmclapiHint")),
        ];
        self.state.provider.update(cx, |select, cx| {
            select.set_label(i18n::t("settings.minecraft.downloadProviderLabel"), cx);
            select.set_options(provider_options, cx);
        });
        let theme_options = vec![
            SelectOption::new("dark", i18n::t("themes.builtin.dark")),
            SelectOption::new("light", i18n::t("themes.builtin.light")),
            SelectOption::new("lima", i18n::t("themes.builtin.lima")),
            SelectOption::new("navidad", i18n::t("themes.builtin.navidad")),
        ];
        self.state.theme.update(cx, |select, cx| {
            select.set_label(i18n::t("settings.launcher.themeLabel"), cx);
            select.set_options(theme_options, cx);
        });
        let mut font_options = vec![SelectOption::new(
            FONT_THEME,
            i18n::t("settings.interface.fonts.theme"),
        )];
        for family in PROJECT_FONTS {
            font_options.push(SelectOption::new(family, family));
        }
        let font_label = i18n::t("settings.interface.font");
        self.state.font_select.update(cx, |select, cx| {
            select.set_label(font_label, cx);
            select.set_options(font_options, cx);
        });
        let provider_label = i18n::t("settings.java.provider");
        let path_placeholder = i18n::t("settings.java.javaPathPlaceholder");
        for card in self.state.jre_cards.values() {
            let vendors = self
                .state
                .jre_available_vendors
                .get(&card.version)
                .cloned()
                .unwrap_or_default();
            card.vendor.update(cx, |select, cx| {
                select.set_label(provider_label.clone(), cx);
                select.set_options(jre_vendor_options(&vendors), cx);
            });
            card.path.update(cx, |input, cx| {
                input.set_placeholder(path_placeholder.clone(), cx);
            });
        }
        let env_key_placeholder = i18n::t("settings.java.envVarKeyPlaceholder");
        let env_value_placeholder = i18n::t("settings.java.envVarValuePlaceholder");
        for (_, key_input, value_input) in &self.state.env_rows {
            key_input.update(cx, |input, cx| {
                input.set_placeholder(env_key_placeholder.clone(), cx);
            });
            value_input.update(cx, |input, cx| {
                input.set_placeholder(env_value_placeholder.clone(), cx);
            });
        }
        settings_options::refresh_language(&self.state.options.entities, cx);
        cx.notify();
    }

    pub fn on_open(&mut self, cx: &mut gpui::Context<Self>) {
        self.load_open_sections(self.state.tab, cx);
    }

    fn load_open_sections(&mut self, tab: usize, cx: &mut gpui::Context<Self>) {
        let sections: &[usize] = match tab {
            0 => &[1],
            1 => &[6, 10],
            3 => &[13],
            _ => &[],
        };
        for &section in sections {
            if self.state.sections.get(section).copied().unwrap_or(true) {
                self.load_section_data(section, cx);
            }
        }
    }

    fn load_section_data(&mut self, section: usize, cx: &mut gpui::Context<Self>) {
        match section {
            1 if !self.state.storage.loaded => self.refresh_storage(cx),
            6 => self.load_recommended_ram(cx),
            10 if !self.state.options.loaded => self.refresh_options_profiles(cx),
            13 => self.ensure_jre_loaded(cx),
            _ => {}
        }
    }

    fn ensure_jre_loaded(&mut self, cx: &mut gpui::Context<Self>) {
        if !self.state.jre_status_loaded {
            self.state.jre_status_loaded = true;
            self.refresh_jre_statuses(cx);
        }
        if !self.state.jre_vendors_loaded {
            self.state.jre_vendors_loaded = true;
            self.load_jre_vendors(cx);
        }
    }

    fn memory_input(&mut self, is_max: bool, value: &str, cx: &mut gpui::Context<Self>) {
        let normalized = value.trim().replace(',', ".");
        let Ok(parsed) = normalized.parse::<f32>() else {
            return;
        };
        if !parsed.is_finite() {
            return;
        }
        if is_max {
            let min = self.state.memory_min_value.clamp(0.5, 64.0);
            let next = clamp_memory_gb(parsed, min, 64.0);
            self.state.memory_max_value = next;
            save_setting_value(
                "max_memory",
                serde_json::json!((next * 1024.0).round() as u32),
            );
        } else {
            let max = self.state.memory_max_value.clamp(0.5, 64.0);
            let next = clamp_memory_gb(parsed, 0.5, max);
            self.state.memory_min_value = next;
            save_setting_value(
                "min_memory",
                serde_json::json!((next * 1024.0).round() as u32),
            );
        }
        cx.notify();
    }

    fn set_memory_value(&mut self, is_max: bool, value: f32, cx: &mut gpui::Context<Self>) {
        if is_max {
            let min = self.state.memory_min_value.clamp(0.5, 64.0);
            let next = clamp_memory_gb(value, min, 64.0);
            self.state.memory_max_value = next;
            self.state.memory_max.update(cx, |input, cx| {
                input.set_value(format_memory_gb(next), cx);
            });
            save_setting_value(
                "max_memory",
                serde_json::json!((next * 1024.0).round() as u32),
            );
        } else {
            let max = self.state.memory_max_value.clamp(0.5, 64.0);
            let next = clamp_memory_gb(value, 0.5, max);
            self.state.memory_min_value = next;
            self.state.memory_min.update(cx, |input, cx| {
                input.set_value(format_memory_gb(next), cx);
            });
            save_setting_value(
                "min_memory",
                serde_json::json!((next * 1024.0).round() as u32),
            );
        }
        cx.notify();
    }

    fn apply_ram_step(&mut self, is_max: bool, delta: f32, cx: &mut gpui::Context<Self>) {
        let current = if is_max {
            self.state.memory_max_value
        } else {
            self.state.memory_min_value
        };
        self.set_memory_value(is_max, current + delta, cx);
    }

    fn load_recommended_ram(&mut self, cx: &mut gpui::Context<Self>) {
        if self.state.ram_loading || self.state.recommended_ram.is_some() {
            return;
        }
        self.state.ram_loading = true;
        cx.notify();
        let handle = tasks::spawn_blocking(system::recommended_ram);
        cx.spawn(async move |this, cx| {
            let recommended = handle.await.ok();
            this.update(cx, |view, cx| {
                view.state.ram_loading = false;
                if let Some(recommended) = recommended {
                    view.state.recommended_ram = Some(recommended);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn apply_recommended_ram(&mut self, cx: &mut gpui::Context<Self>) {
        let Some(ram) = self.state.recommended_ram else {
            self.load_recommended_ram(cx);
            return;
        };
        let max = clamp_memory_gb(ram.max_gb as f32, 0.5, 64.0);
        let min = clamp_memory_gb(ram.min_gb as f32, 0.5, max);
        self.state.memory_min_value = min;
        self.state.memory_max_value = max;
        self.state.memory_min.update(cx, |input, cx| {
            input.set_value(format_memory_gb(min), cx);
        });
        self.state.memory_max.update(cx, |input, cx| {
            input.set_value(format_memory_gb(max), cx);
        });
        save_setting_value(
            "min_memory",
            serde_json::json!((min * 1024.0).round() as u32),
        );
        save_setting_value(
            "max_memory",
            serde_json::json!((max * 1024.0).round() as u32),
        );
        cx.notify();
    }

    fn apply_jvm_preset(&mut self, preset: &'static str, cx: &mut gpui::Context<Self>) {
        let args = jvm_preset_args(preset).to_string();
        self.state.jvm_args_value = args.clone();
        self.state.jvm_args.update(cx, |area, cx| {
            area.set_value(args.clone(), cx);
        });
        save_setting_value("jvm_args", serde_json::Value::String(args));
        cx.notify();
    }

    fn refresh_options_profiles(&mut self, cx: &mut gpui::Context<Self>) {
        if self.state.options.loading {
            return;
        }
        self.state.options.loading = true;
        cx.notify();
        let handle = tasks::spawn_blocking(options_profiles::list_options_profiles);
        cx.spawn(async move |this, cx| {
            let profiles = handle.await.unwrap_or_default();
            this.update(cx, |view, cx| {
                view.state.options.profiles = profiles;
                view.state.options.loading = false;
                view.state.options.loaded = true;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn options_sync_editor(&mut self, cx: &mut gpui::Context<Self>) {
        let Some(editor) = self.state.options.editing.clone() else {
            return;
        };
        self.state
            .options
            .entities
            .name_input
            .update(cx, |input, cx| input.set_value(editor.name.clone(), cx));
        if editor.mode == "advanced" {
            self.state
                .options
                .entities
                .content_area
                .update(cx, |area, cx| {
                    area.set_value(editor.content.clone(), cx);
                });
        }
        let values = minecraft_options::parse_options(&editor.content);
        for option in minecraft_options::OPTIONS {
            match option.kind {
                minecraft_options::OptionKind::Range { .. } => {
                    if let Some(slider) =
                        self.state.options.entities.sliders.get(option.key).cloned()
                    {
                        let display = minecraft_options::range_display_value(
                            option,
                            values.get(option.key).map(String::as_str),
                        );
                        slider.update(cx, |slider, cx| slider.set_value(display, cx));
                    }
                }
                minecraft_options::OptionKind::Select { .. } => {
                    if let Some(select) =
                        self.state.options.entities.selects.get(option.key).cloned()
                    {
                        let raw = values
                            .get(option.key)
                            .map(String::as_str)
                            .unwrap_or(option.default_raw);
                        select.update(cx, |select, cx| select.set_value(raw, cx));
                    }
                }
                minecraft_options::OptionKind::Toggle => {}
            }
        }
    }

    fn options_start_create(&mut self, preset: Option<&'static str>, cx: &mut gpui::Context<Self>) {
        let preset_id = preset.unwrap_or("vanilla");
        let editor = settings_options::OptionsEditor {
            id: None,
            name: preset
                .map(minecraft_options::preset_name)
                .unwrap_or_default(),
            content: minecraft_options::preset_content(preset_id),
            mode: "visual",
        };
        self.state.options.editing = Some(editor);
        self.state.options.error.clear();
        self.state.options.notice.clear();
        self.state.options.search_text.clear();
        self.state
            .options
            .entities
            .search_input
            .update(cx, |input, cx| input.set_value("", cx));
        self.options_sync_editor(cx);
        cx.notify();
    }

    fn options_start_edit(&mut self, id: String, cx: &mut gpui::Context<Self>) {
        let Some(profile) = self
            .state
            .options
            .profiles
            .iter()
            .find(|profile| profile.id == id)
            .cloned()
        else {
            return;
        };
        self.state.options.editing = Some(settings_options::OptionsEditor {
            id: Some(profile.id),
            name: profile.name,
            content: profile.content,
            mode: "visual",
        });
        self.state.options.error.clear();
        self.state.options.notice.clear();
        self.state.options.search_text.clear();
        self.state
            .options
            .entities
            .search_input
            .update(cx, |input, cx| input.set_value("", cx));
        self.options_sync_editor(cx);
        cx.notify();
    }

    fn options_cancel(&mut self, cx: &mut gpui::Context<Self>) {
        if self.state.options.busy {
            return;
        }
        self.state.options.editing = None;
        cx.notify();
    }

    fn options_set_mode(&mut self, mode: &'static str, cx: &mut gpui::Context<Self>) {
        if let Some(editor) = self.state.options.editing.as_mut() {
            editor.mode = if mode == "advanced" {
                "advanced"
            } else {
                "visual"
            };
        }
        self.options_sync_editor(cx);
        cx.notify();
    }

    fn options_set_option(
        &mut self,
        key: &'static str,
        value: String,
        cx: &mut gpui::Context<Self>,
    ) {
        let next = {
            let Some(editor) = self.state.options.editing.as_mut() else {
                return;
            };
            editor.content = minecraft_options::set_option(&editor.content, key, &value);
            (editor.content.clone(), editor.mode == "advanced")
        };
        if next.1 {
            self.state
                .options
                .entities
                .content_area
                .update(cx, |area, cx| {
                    area.set_value(next.0, cx);
                });
        }
        cx.notify();
    }

    fn options_reset_option(&mut self, key: &'static str, cx: &mut gpui::Context<Self>) {
        let next = {
            let Some(editor) = self.state.options.editing.as_mut() else {
                return;
            };
            editor.content = minecraft_options::remove_option(&editor.content, key);
            (editor.content.clone(), editor.mode == "advanced")
        };
        if next.1 {
            self.state
                .options
                .entities
                .content_area
                .update(cx, |area, cx| {
                    area.set_value(next.0, cx);
                });
        }
        if let Some(option) = minecraft_options::option_by_key(key) {
            match option.kind {
                minecraft_options::OptionKind::Range { .. } => {
                    if let Some(slider) = self.state.options.entities.sliders.get(key).cloned() {
                        let display = minecraft_options::range_display_value(option, None);
                        slider.update(cx, |slider, cx| slider.set_value(display, cx));
                    }
                }
                minecraft_options::OptionKind::Select { .. } => {
                    if let Some(select) = self.state.options.entities.selects.get(key).cloned() {
                        select.update(cx, |select, cx| select.set_value(option.default_raw, cx));
                    }
                }
                minecraft_options::OptionKind::Toggle => {}
            }
        }
        cx.notify();
    }

    fn options_clear_search(&mut self, cx: &mut gpui::Context<Self>) {
        self.state.options.search_text.clear();
        self.state
            .options
            .entities
            .search_input
            .update(cx, |input, cx| input.set_value("", cx));
        cx.notify();
    }

    fn options_save(&mut self, cx: &mut gpui::Context<Self>) {
        if self.state.options.busy {
            return;
        }
        let Some(editor) = self.state.options.editing.clone() else {
            return;
        };
        let name = editor.name.trim().to_string();
        if name.is_empty() {
            self.state.options.error = i18n::t("optionsProfiles.nameRequired");
            self.state.options.notice.clear();
            cx.notify();
            return;
        }
        self.state.options.busy = true;
        self.state.options.error.clear();
        self.state.options.notice.clear();
        cx.notify();
        let handle = tasks::spawn_blocking(move || match editor.id {
            Some(id) => options_profiles::update_options_profile(&id, &name, &editor.content)
                .map(|_| "optionsProfiles.updated"),
            None => options_profiles::create_options_profile(&name, &editor.content)
                .map(|_| "optionsProfiles.created"),
        });
        cx.spawn(async move |this, cx| {
            let result = handle.await.unwrap_or_else(|error| Err(error.to_string()));
            this.update(cx, |view, cx| {
                view.state.options.busy = false;
                match result {
                    Ok(message) => {
                        view.state.options.editing = None;
                        view.state.options.notice = i18n::t(message);
                        view.state.options.error.clear();
                        view.refresh_options_profiles(cx);
                    }
                    Err(error) => {
                        view.state.options.notice.clear();
                        view.state.options.error = error;
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn options_duplicate(&mut self, id: String, cx: &mut gpui::Context<Self>) {
        if self.state.options.busy {
            return;
        }
        let Some(profile) = self
            .state
            .options
            .profiles
            .iter()
            .find(|profile| profile.id == id)
            .cloned()
        else {
            return;
        };
        self.state.options.busy = true;
        self.state.options.error.clear();
        self.state.options.notice.clear();
        cx.notify();
        let name = i18n::t_params("optionsProfiles.copyName", &[("name", &profile.name)]);
        let content = profile.content;
        let handle = tasks::spawn_blocking(move || {
            options_profiles::create_options_profile(&name, &content)
        });
        cx.spawn(async move |this, cx| {
            let result = handle.await.unwrap_or_else(|error| Err(error.to_string()));
            this.update(cx, |view, cx| {
                view.state.options.busy = false;
                match result {
                    Ok(_) => {
                        view.state.options.notice = i18n::t("optionsProfiles.created");
                        view.state.options.error.clear();
                        view.refresh_options_profiles(cx);
                    }
                    Err(error) => {
                        view.state.options.notice.clear();
                        view.state.options.error = error;
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn options_delete_confirm(&mut self, id: String, cx: &mut gpui::Context<Self>) {
        if self.state.options.busy {
            return;
        }
        let Some(profile) = self
            .state
            .options
            .profiles
            .iter()
            .find(|profile| profile.id == id)
            .cloned()
        else {
            return;
        };
        let description = i18n::t_params(
            "optionsProfiles.deleteConfirmDesc",
            &[("name", &profile.name)],
        );
        let title = i18n::t("optionsProfiles.deleteConfirmTitle");
        let handle = tasks::spawn_blocking(move || {
            rfd::MessageDialog::new()
                .set_title(title)
                .set_description(description)
                .set_level(rfd::MessageLevel::Warning)
                .set_buttons(rfd::MessageButtons::OkCancel)
                .show()
                == rfd::MessageDialogResult::Ok
        });
        cx.spawn(async move |this, cx| {
            if handle.await.unwrap_or(false) {
                this.update(cx, |view, cx| view.options_delete_confirmed(id, cx))
                    .ok();
            }
        })
        .detach();
    }

    fn options_delete_confirmed(&mut self, id: String, cx: &mut gpui::Context<Self>) {
        self.state.options.busy = true;
        self.state.options.error.clear();
        self.state.options.notice.clear();
        cx.notify();
        let delete_id = id.clone();
        let handle =
            tasks::spawn_blocking(move || options_profiles::delete_options_profile(&delete_id));
        cx.spawn(async move |this, cx| {
            let result = handle.await.unwrap_or_else(|error| Err(error.to_string()));
            this.update(cx, |view, cx| {
                view.state.options.busy = false;
                match result {
                    Ok(()) => {
                        if view
                            .state
                            .options
                            .editing
                            .as_ref()
                            .and_then(|editor| editor.id.as_deref())
                            == Some(id.as_str())
                        {
                            view.state.options.editing = None;
                        }
                        view.state.options.notice = i18n::t("optionsProfiles.deleted");
                        view.state.options.error.clear();
                        view.refresh_options_profiles(cx);
                    }
                    Err(error) => {
                        view.state.options.notice.clear();
                        view.state.options.error = error;
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn options_import(&mut self, cx: &mut gpui::Context<Self>) {
        if self.state.options.busy {
            return;
        }
        let title = i18n::t("optionsProfiles.importFromFile");
        let handle = tasks::spawn_blocking(move || {
            rfd::FileDialog::new()
                .set_title(title)
                .add_filter("options.txt", &["txt"])
                .pick_file()
        });
        cx.spawn(async move |this, cx| {
            let picked = handle.await.ok().flatten();
            if let Some(path) = picked {
                this.update(cx, |view, cx| {
                    view.options_import_path(path.to_string_lossy().to_string(), cx);
                })
                .ok();
            }
        })
        .detach();
    }

    fn options_import_path(&mut self, path: String, cx: &mut gpui::Context<Self>) {
        self.state.options.busy = true;
        self.state.options.error.clear();
        self.state.options.notice.clear();
        cx.notify();
        let handle = tasks::spawn_blocking(move || {
            options_profiles::import_options_profile_from_file(&path, "")
        });
        cx.spawn(async move |this, cx| {
            let result = handle.await.unwrap_or_else(|error| Err(error.to_string()));
            this.update(cx, |view, cx| {
                view.state.options.busy = false;
                match result {
                    Ok(_) => {
                        view.state.options.notice = i18n::t("optionsProfiles.created");
                        view.state.options.error.clear();
                        view.refresh_options_profiles(cx);
                    }
                    Err(error) => {
                        view.state.options.notice.clear();
                        view.state.options.error = error;
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn refresh_storage(&mut self, cx: &mut gpui::Context<Self>) {
        self.state.storage.loaded = true;
        self.refresh_instances_info(cx);
        self.refresh_shared_info(cx);
        self.refresh_cache_info(cx);
    }

    fn refresh_instances_info(&mut self, cx: &mut gpui::Context<Self>) {
        {
            let storage = &mut self.state.storage;
            if storage.instances_info.is_none() {
                storage.instances_loading = true;
            }
            storage.instances_gen = storage.instances_gen.wrapping_add(1);
        }
        let token = self.state.storage.instances_gen;
        let handle = tasks::spawn_blocking(storage::instances_dir_info);
        cx.spawn(async move |this, cx| {
            let info = handle.await.ok();
            this.update(cx, |view, cx| {
                if view.state.storage.instances_gen != token {
                    return;
                }
                view.state.storage.instances_loading = false;
                if let Some(info) = info {
                    view.state.storage.instances_info = Some(info);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn refresh_shared_info(&mut self, cx: &mut gpui::Context<Self>) {
        {
            let storage = &mut self.state.storage;
            if storage.shared_info.is_none() {
                storage.shared_loading = true;
            }
            storage.shared_gen = storage.shared_gen.wrapping_add(1);
        }
        let token = self.state.storage.shared_gen;
        let handle = tasks::spawn_blocking(storage::shared_dir_info);
        cx.spawn(async move |this, cx| {
            let info = handle.await.ok();
            this.update(cx, |view, cx| {
                if view.state.storage.shared_gen != token {
                    return;
                }
                view.state.storage.shared_loading = false;
                if let Some(info) = info {
                    view.state.storage.shared_info = Some(info);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn refresh_cache_info(&mut self, cx: &mut gpui::Context<Self>) {
        {
            let storage = &mut self.state.storage;
            if storage.cache_info.is_none() {
                storage.cache_loading = true;
            }
            storage.cache_gen = storage.cache_gen.wrapping_add(1);
        }
        let token = self.state.storage.cache_gen;
        let handle = tasks::spawn_blocking(storage::cache_info);
        cx.spawn(async move |this, cx| {
            let info = handle.await.ok();
            this.update(cx, |view, cx| {
                if view.state.storage.cache_gen != token {
                    return;
                }
                view.state.storage.cache_loading = false;
                if let Some(info) = info {
                    view.state.storage.cache_info = Some(info);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn pick_instances_dir(&mut self, cx: &mut gpui::Context<Self>) {
        if self.state.storage.instances_moving {
            return;
        }
        let title = i18n::t("settings.storage.pickTitle");
        let handle =
            tasks::spawn_blocking(move || rfd::FileDialog::new().set_title(title).pick_folder());
        cx.spawn(async move |this, cx| {
            let picked = handle.await.ok().flatten();
            if let Some(path) = picked {
                this.update(cx, |view, cx| {
                    view.start_instances_move(InstancesMoveKind::Change(path), cx);
                })
                .ok();
            }
        })
        .detach();
    }

    fn start_instances_move(&mut self, kind: InstancesMoveKind, cx: &mut gpui::Context<Self>) {
        if self.state.storage.instances_moving {
            return;
        }
        let token = {
            let storage = &mut self.state.storage;
            storage.move_gen = storage.move_gen.wrapping_add(1);
            storage.instances_moving = true;
            storage.instances_cancelling = false;
            storage.instances_progress = None;
            storage.instances_result = None;
            storage.instances_error.clear();
            storage.move_gen
        };
        let (tx, mut rx) = mpsc::unbounded_channel::<storage::MoveProgress>();
        cx.spawn(async move |this, cx| {
            while let Some(event) = rx.recv().await {
                this.update(cx, |view, cx| {
                    if view.state.storage.move_gen != token || !view.state.storage.instances_moving
                    {
                        return;
                    }
                    view.state.storage.instances_progress = Some(event);
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
        let handle = tasks::spawn_blocking(move || {
            let mut on_progress = |event: storage::MoveProgress| {
                let _ = tx.send(event);
            };
            match kind {
                InstancesMoveKind::Change(path) => {
                    storage::change_instances_dir(path, &mut on_progress)
                }
                InstancesMoveKind::Reset => storage::change_instances_dir(
                    storage::default_instances_dir(),
                    &mut on_progress,
                ),
            }
        });
        let on_changed = self.on_instances_dir_changed.clone();
        cx.spawn(async move |this, cx| {
            let result = handle.await.unwrap_or_else(|error| {
                Err(i18n::t_params(
                    "settings.storage.moveTaskFailed",
                    &[("error", &error.to_string())],
                ))
            });
            let changed = result.is_ok();
            this.update(cx, |view, cx| {
                if view.state.storage.move_gen != token {
                    return;
                }
                let storage = &mut view.state.storage;
                storage.instances_moving = false;
                storage.instances_cancelling = false;
                storage.instances_progress = None;
                match result {
                    Ok(result) => {
                        storage.instances_error.clear();
                        storage.instances_result = Some(result);
                    }
                    Err(error) => {
                        storage.instances_result = None;
                        storage.instances_error = error;
                    }
                }
                view.refresh_instances_info(cx);
                cx.notify();
            })
            .ok();
            if changed && let Some(handler) = on_changed {
                cx.update(|cx| handler(cx));
            }
        })
        .detach();
    }

    fn pick_shared_dir(&mut self, cx: &mut gpui::Context<Self>) {
        if self.state.storage.shared_busy {
            return;
        }
        let handle = tasks::spawn_blocking(|| {
            let path = rfd::FileDialog::new()
                .set_title(i18n::t("settings.storage.sharedPickTitle"))
                .pick_folder()?;
            let confirmed = rfd::MessageDialog::new()
                .set_title(i18n::t("settings.storage.sharedChangeTitle"))
                .set_description(i18n::t("settings.storage.sharedChangeDesc"))
                .set_level(rfd::MessageLevel::Warning)
                .set_buttons(rfd::MessageButtons::OkCancel)
                .show()
                == rfd::MessageDialogResult::Ok;
            confirmed.then_some(path)
        });
        cx.spawn(async move |this, cx| {
            let picked = handle.await.ok().flatten();
            if let Some(path) = picked {
                this.update(cx, |view, cx| {
                    view.run_shared_operation(SharedOp::Change(path), cx);
                })
                .ok();
            }
        })
        .detach();
    }

    fn confirm_shared_purge(&mut self, cx: &mut gpui::Context<Self>) {
        if self.state.storage.shared_busy {
            return;
        }
        let Some(info) = self.state.storage.shared_info.as_ref() else {
            return;
        };
        let description = i18n::t_params(
            "settings.storage.sharedPurgeDesc",
            &[("usage", &usage_label(info.total))],
        );
        let title = i18n::t("settings.storage.sharedPurgeTitle");
        let handle = tasks::spawn_blocking(move || {
            rfd::MessageDialog::new()
                .set_title(title)
                .set_description(description)
                .set_level(rfd::MessageLevel::Warning)
                .set_buttons(rfd::MessageButtons::OkCancel)
                .show()
                == rfd::MessageDialogResult::Ok
        });
        cx.spawn(async move |this, cx| {
            if handle.await.unwrap_or(false) {
                this.update(cx, |view, cx| {
                    view.run_shared_operation(SharedOp::Purge, cx);
                })
                .ok();
            }
        })
        .detach();
    }

    fn run_shared_operation(&mut self, op: SharedOp, cx: &mut gpui::Context<Self>) {
        if self.state.storage.shared_busy {
            return;
        }
        {
            let storage = &mut self.state.storage;
            storage.shared_busy = true;
            storage.shared_error.clear();
            storage.shared_result.clear();
        }
        let is_purge = matches!(op, SharedOp::Purge);
        let handle = tasks::spawn_blocking(move || match op {
            SharedOp::Change(path) => storage::change_shared_dir(path),
            SharedOp::Reset => storage::reset_shared_dir(),
            SharedOp::Purge => storage::purge_shared_dir(),
        });
        cx.spawn(async move |this, cx| {
            let result = handle.await.unwrap_or_else(|error| {
                Err(i18n::t_params(
                    "settings.storage.purgeTaskFailed",
                    &[("error", &error.to_string())],
                ))
            });
            this.update(cx, |view, cx| {
                let storage = &mut view.state.storage;
                storage.shared_busy = false;
                match result {
                    Ok(usage) => {
                        storage.shared_error.clear();
                        let size = format_bytes(usage.bytes);
                        let files = files_label(usage.files);
                        storage.shared_result = if is_purge {
                            i18n::t_params(
                                "settings.storage.sharedPurged",
                                &[("size", &size), ("files", &files)],
                            )
                        } else {
                            i18n::t_params("settings.storage.sharedUpdated", &[("size", &size)])
                        };
                    }
                    Err(error) => {
                        storage.shared_result.clear();
                        storage.shared_error = error;
                    }
                }
                view.refresh_shared_info(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn confirm_cache_purge(&mut self, cx: &mut gpui::Context<Self>) {
        if self.state.storage.cache_busy {
            return;
        }
        let Some(info) = self.state.storage.cache_info.as_ref() else {
            return;
        };
        let description = i18n::t_params(
            "settings.storage.cachePurgeDesc",
            &[("usage", &usage_label(info.total))],
        );
        let title = i18n::t("settings.storage.cachePurgeTitle");
        let handle = tasks::spawn_blocking(move || {
            rfd::MessageDialog::new()
                .set_title(title)
                .set_description(description)
                .set_level(rfd::MessageLevel::Warning)
                .set_buttons(rfd::MessageButtons::OkCancel)
                .show()
                == rfd::MessageDialogResult::Ok
        });
        cx.spawn(async move |this, cx| {
            if handle.await.unwrap_or(false) {
                this.update(cx, |view, cx| {
                    view.run_cache_purge(cx);
                })
                .ok();
            }
        })
        .detach();
    }

    fn run_cache_purge(&mut self, cx: &mut gpui::Context<Self>) {
        if self.state.storage.cache_busy {
            return;
        }
        {
            let storage = &mut self.state.storage;
            storage.cache_busy = true;
            storage.cache_error.clear();
            storage.cache_result.clear();
        }
        let handle = tasks::spawn_blocking(storage::purge_cache);
        cx.spawn(async move |this, cx| {
            let result = handle.await.unwrap_or_else(|error| {
                Err(i18n::t_params(
                    "settings.storage.purgeTaskFailed",
                    &[("error", &error.to_string())],
                ))
            });
            this.update(cx, |view, cx| {
                let storage = &mut view.state.storage;
                storage.cache_busy = false;
                match result {
                    Ok(usage) => {
                        storage.cache_error.clear();
                        let size = format_bytes(usage.bytes);
                        let files = files_label(usage.files);
                        storage.cache_result = i18n::t_params(
                            "settings.storage.cachePurged",
                            &[("size", &size), ("files", &files)],
                        );
                    }
                    Err(error) => {
                        storage.cache_result.clear();
                        storage.cache_error = error;
                    }
                }
                view.refresh_cache_info(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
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
                    view.state
                        .jre_available_vendors
                        .insert(version, available.clone());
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

    fn build_handlers(
        weak: gpui::WeakEntity<Self>,
        on_close: CloseCallback,
        on_theme_change: ThemeCallback,
        interface_prefs: Rc<RefCell<InterfacePreferences>>,
        on_update_channel: CallbackSlot1<String>,
        on_update_check: CallbackSlot,
        on_update_install: CallbackSlot,
    ) -> SettingsHandlers {
        SettingsHandlers {
            on_close: {
                let callback = on_close;
                Rc::new(move |window, cx| {
                    if let Some(callback) = callback.borrow().as_ref() {
                        callback(window, cx);
                    }
                })
            },
            on_tab: {
                let weak = weak.clone();
                Rc::new(move |index, _event, _window, cx| {
                    weak.update(cx, |view, cx| {
                        view.state.tab = index;
                        view.load_open_sections(index, cx);
                        cx.notify();
                    })
                    .ok();
                })
            },
            on_section: {
                let weak = weak.clone();
                Rc::new(move |index, _window, cx| {
                    weak.update(cx, |view, cx| {
                        let Some(open) = view.state.sections.get_mut(index) else {
                            return;
                        };
                        *open = !*open;
                        let now_open = *open;
                        save_setting_value(
                            "settings_sections",
                            serde_json::json!(view.state.sections),
                        );
                        view.state.animating_sections[index] = true;
                        view.state.section_animation_ids[index] =
                            view.state.section_animation_ids[index].wrapping_add(1);
                        let animation_id = view.state.section_animation_ids[index];
                        if now_open {
                            view.load_section_data(index, cx);
                        }
                        cx.spawn(async move |this, cx| {
                            cx.background_executor()
                                .timer(Duration::from_millis(280))
                                .await;
                            this.update(cx, |view, cx| {
                                if view.state.section_animation_ids[index] == animation_id
                                    && view.state.animating_sections[index]
                                {
                                    view.state.animating_sections[index] = false;
                                    cx.notify();
                                }
                            })
                            .ok();
                        })
                        .detach();
                        cx.notify();
                    })
                    .ok();
                })
            },
            on_bool: {
                let weak = weak.clone();
                Rc::new(move |key, value, _window, cx| {
                    save_setting_bool(key, value);
                    if key == "discord_presence" {
                        if value {
                            tasks::spawn(async {
                                crate::services::discord_presence::init().await;
                            });
                        } else {
                            tasks::spawn(async {
                                crate::services::discord_presence::shutdown().await;
                            });
                        }
                    }
                    weak.update(cx, |view, cx| {
                        view.state.bools.insert(key.to_string(), value);
                        cx.notify();
                    })
                    .ok();
                })
            },
            on_ram_step: {
                let weak = weak.clone();
                Rc::new(move |is_max, delta, _window, cx| {
                    weak.update(cx, |view, cx| view.apply_ram_step(is_max, delta, cx))
                        .ok();
                })
            },
            on_ram_recommended: {
                let weak = weak.clone();
                Rc::new(move |_window, cx| {
                    weak.update(cx, |view, cx| view.apply_recommended_ram(cx))
                        .ok();
                })
            },
            on_jvm_preset: {
                let weak = weak.clone();
                Rc::new(move |preset, _window, cx| {
                    weak.update(cx, |view, cx| view.apply_jvm_preset(preset, cx))
                        .ok();
                })
            },
            on_theme_select: {
                let weak = weak.clone();
                let callback = on_theme_change.clone();
                Rc::new(move |id, origin, window, cx| {
                    save_setting_value("theme", serde_json::Value::String(id.clone()));
                    if let Some(callback) = callback.borrow().as_ref() {
                        callback(id.clone(), origin, window, cx);
                    }
                    weak.update(cx, |view, cx| {
                        view.state.theme_id = id;
                        cx.notify();
                    })
                    .ok();
                })
            },
            on_theme_import: {
                let weak = weak.clone();
                let callback = on_theme_change.clone();
                Rc::new(move |window, cx| {
                    let handle =
                        tasks::spawn_blocking(crate::services::theme_import::import_dialog);
                    let window_handle = window.window_handle();
                    let weak = weak.clone();
                    let callback = callback.clone();
                    cx.spawn(async move |cx| {
                        let Ok(Ok(Some(id))) = handle.await else {
                            return;
                        };
                        let theme_id = format!("user:{id}");
                        save_setting_value("theme", serde_json::Value::String(theme_id.clone()));
                        let _ = cx.update_window(window_handle, |_view, window, cx| {
                            let origin = window.mouse_position();
                            if let Some(callback) = callback.borrow().as_ref() {
                                callback(theme_id.clone(), origin, window, cx);
                            }
                        });
                        weak.update(cx, |view, cx| {
                            view.state.theme_id = theme_id;
                            cx.notify();
                        })
                        .ok();
                    })
                    .detach();
                })
            },
            on_theme_export: {
                let weak = weak.clone();
                Rc::new(move |id, _window, cx| {
                    let handle = tasks::spawn_blocking(move || {
                        crate::services::theme_import::export_dialog(&id)
                    });
                    let weak = weak.clone();
                    cx.spawn(async move |cx| {
                        let _ = handle.await;
                        weak.update(cx, |_view, cx| cx.notify()).ok();
                    })
                    .detach();
                })
            },
            on_update_channel: {
                let weak = weak.clone();
                let slot = on_update_channel;
                Rc::new(move |channel, window, cx| {
                    let external = weak
                        .update(cx, |view, cx| {
                            view.state.update_channel = channel.clone();
                            cx.notify();
                            slot.borrow().clone()
                        })
                        .ok()
                        .flatten();
                    if let Some(callback) = external {
                        callback(channel, window, cx);
                    }
                })
            },
            on_check_updates: {
                let weak = weak.clone();
                let slot = on_update_check;
                Rc::new(move |window, cx| {
                    let external = weak
                        .update(cx, |_view, _cx| slot.borrow().clone())
                        .ok()
                        .flatten();
                    if let Some(callback) = external {
                        callback(window, cx);
                    }
                })
            },
            on_install_update: {
                let weak = weak.clone();
                let slot = on_update_install;
                Rc::new(move |window, cx| {
                    let external = weak
                        .update(cx, |_view, _cx| slot.borrow().clone())
                        .ok()
                        .flatten();
                    if let Some(callback) = external {
                        callback(window, cx);
                    }
                })
            },
            on_theme_delete: {
                let weak = weak.clone();
                let callback = on_theme_change;
                Rc::new(move |id, origin, window, cx| {
                    if crate::services::theme::delete_theme(&id).is_err() {
                        return;
                    }
                    let active_id = weak
                        .read_with(cx, |view, _| view.state.theme_id.clone())
                        .unwrap_or_default();
                    let was_active = active_id == id
                        || id.strip_prefix("user:") == Some(active_id.as_str())
                        || active_id.strip_prefix("user:") == Some(id.as_str());
                    if was_active {
                        save_setting_value("theme", serde_json::Value::String("dark".into()));
                        if let Some(callback) = callback.borrow().as_ref() {
                            callback("dark".to_string(), origin, window, cx);
                        }
                        weak.update(cx, |view, cx| {
                            view.state.theme_id = "dark".to_string();
                            cx.notify();
                        })
                        .ok();
                    } else {
                        weak.update(cx, |_view, cx| cx.notify()).ok();
                    }
                })
            },
            on_env_add: {
                let weak = weak.clone();
                Rc::new(move |_window, cx| {
                    weak.update(cx, |view, cx| {
                        let id = view.state.env_next_id;
                        view.state.env_next_id += 1;
                        view.state
                            .env_vars
                            .borrow_mut()
                            .insert(id, EnvVarData::default());
                        let shared = view.state.env_vars.clone();
                        let tokens = view.tokens;
                        let (key, value) = make_env_row(cx, &tokens, &shared, id, "", "");
                        view.state.env_rows.push((id, key, value));
                        cx.notify();
                    })
                    .ok();
                })
            },
            on_env_remove: {
                let weak = weak.clone();
                Rc::new(move |id, _window, cx| {
                    weak.update(cx, |view, cx| {
                        view.state.env_vars.borrow_mut().remove(&id);
                        view.state.env_rows.retain(|(row_id, _, _)| *row_id != id);
                        view.state.persist_env_vars();
                        cx.notify();
                    })
                    .ok();
                })
            },
            on_save: {
                let weak = weak.clone();
                Rc::new(move |_window, cx| {
                    weak.update(cx, |view, cx| {
                        view.state.saving = true;
                        cx.notify();
                    })
                    .ok();
                    let weak = weak.clone();
                    cx.spawn(async move |cx| {
                        cx.background_executor()
                            .timer(Duration::from_millis(1000))
                            .await;
                        weak.update(cx, |view, cx| {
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
            on_jre_managed: {
                let weak = weak.clone();
                Rc::new(move |version, managed, _window, cx| {
                    weak.update(cx, |view, cx| {
                        view.state.jre_managed.insert(version, managed);
                        save_setting_bool(&format!("jre{version}_managed"), managed);
                        cx.notify();
                    })
                    .ok();
                })
            },
            on_jre_install: {
                let weak = weak.clone();
                Rc::new(move |version, _window, cx| {
                    weak.update(cx, |view, cx| {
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
                    })
                    .ok();
                })
            },
            on_jre_uninstall: {
                let weak = weak.clone();
                Rc::new(move |version, _window, cx| {
                    weak.update(cx, |view, cx| {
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
                    })
                    .ok();
                })
            },
            on_jre_detect: {
                let weak = weak.clone();
                Rc::new(move |_window, cx| {
                    weak.update(cx, |view, cx| view.detect_jre_paths(cx)).ok();
                })
            },
            on_measure_section: {
                let weak = weak.clone();
                Rc::new(move |index, height, window, cx| {
                    let weak = weak.clone();
                    window.defer(cx, move |_window, cx| {
                        weak.update(cx, |view, cx| {
                            let Some(slot) = view.state.section_heights.get_mut(index) else {
                                return;
                            };
                            if (*slot - height).abs() > 0.5 {
                                *slot = height;
                                cx.notify();
                            }
                        })
                        .ok();
                    });
                })
            },
            on_interface_scale: {
                let weak = weak.clone();
                let prefs = interface_prefs.clone();
                Rc::new(move |scale, window, cx| {
                    prefs.borrow_mut().scale = scale;
                    let snapshot = prefs.borrow().clone();
                    snapshot.apply_appearance();
                    snapshot.save();
                    window.set_zoom_factor(scale as f32 / 100.0);
                    cx.refresh_windows();
                    weak.update(cx, |view, cx| {
                        view.state.font_select.update(cx, |select, cx| {
                            select.set_value(snapshot.font.clone(), cx);
                        });
                        cx.notify();
                    })
                    .ok();
                })
            },
            on_interface_density: {
                let weak = weak.clone();
                let prefs = interface_prefs.clone();
                Rc::new(move |density, _window, cx| {
                    prefs.borrow_mut().density = density;
                    let snapshot = prefs.borrow().clone();
                    snapshot.apply_appearance();
                    snapshot.save();
                    cx.refresh_windows();
                    weak.update(cx, |view, cx| {
                        view.state.font_select.update(cx, |select, cx| {
                            select.set_value(snapshot.font.clone(), cx);
                        });
                        cx.notify();
                    })
                    .ok();
                })
            },
            on_interface_reset: {
                let weak = weak.clone();
                let prefs = interface_prefs;
                Rc::new(move |window, cx| {
                    let snapshot = InterfacePreferences::default();
                    *prefs.borrow_mut() = snapshot.clone();
                    snapshot.apply_appearance();
                    snapshot.save();
                    window.set_zoom_factor(1.0);
                    cx.refresh_windows();
                    weak.update(cx, |view, cx| {
                        view.state.font_select.update(cx, |select, cx| {
                            select.set_value(FONT_THEME, cx);
                        });
                        cx.notify();
                    })
                    .ok();
                })
            },
            storage: StorageHandlers {
                on_copy: {
                    let weak = weak.clone();
                    Rc::new(move |path, _window, cx| {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(path.clone()));
                        weak.update(cx, |view, cx| {
                            let storage = &mut view.state.storage;
                            storage.copy_token = storage.copy_token.wrapping_add(1);
                            let token = storage.copy_token;
                            storage.copied_path = Some(path.clone());
                            cx.notify();
                            cx.spawn(async move |this, cx| {
                                cx.background_executor()
                                    .timer(Duration::from_millis(1800))
                                    .await;
                                this.update(cx, |view, cx| {
                                    if view.state.storage.copy_token == token
                                        && view.state.storage.copied_path.as_deref()
                                            == Some(path.as_str())
                                    {
                                        view.state.storage.copied_path = None;
                                        cx.notify();
                                    }
                                })
                                .ok();
                            })
                            .detach();
                        })
                        .ok();
                    })
                },
                on_instances_pick: {
                    let weak = weak.clone();
                    Rc::new(move |_window, cx| {
                        weak.update(cx, |view, cx| view.pick_instances_dir(cx)).ok();
                    })
                },
                on_instances_reset: {
                    let weak = weak.clone();
                    Rc::new(move |_window, cx| {
                        weak.update(cx, |view, cx| {
                            view.start_instances_move(InstancesMoveKind::Reset, cx);
                        })
                        .ok();
                    })
                },
                on_instances_cancel: {
                    let weak = weak.clone();
                    Rc::new(move |_window, cx| {
                        weak.update(cx, |view, cx| {
                            view.state.storage.instances_cancelling = true;
                            storage::cancel_instances_dir_change();
                            cx.notify();
                        })
                        .ok();
                    })
                },
                on_shared_pick: {
                    let weak = weak.clone();
                    Rc::new(move |_window, cx| {
                        weak.update(cx, |view, cx| view.pick_shared_dir(cx)).ok();
                    })
                },
                on_shared_reset: {
                    let weak = weak.clone();
                    Rc::new(move |_window, cx| {
                        weak.update(cx, |view, cx| {
                            view.run_shared_operation(SharedOp::Reset, cx);
                        })
                        .ok();
                    })
                },
                on_shared_purge: {
                    let weak = weak.clone();
                    Rc::new(move |_window, cx| {
                        weak.update(cx, |view, cx| view.confirm_shared_purge(cx))
                            .ok();
                    })
                },
                on_cache_purge: {
                    let weak = weak.clone();
                    Rc::new(move |_window, cx| {
                        weak.update(cx, |view, cx| view.confirm_cache_purge(cx))
                            .ok();
                    })
                },
            },
            options: OptionsHandlers {
                on_new: {
                    let weak = weak.clone();
                    Rc::new(move |_window, cx| {
                        weak.update(cx, |view, cx| view.options_start_create(None, cx))
                            .ok();
                    })
                },
                on_preset: {
                    let weak = weak.clone();
                    Rc::new(move |preset, _window, cx| {
                        weak.update(cx, |view, cx| {
                            view.options_start_create(Some(preset), cx);
                        })
                        .ok();
                    })
                },
                on_import: {
                    let weak = weak.clone();
                    Rc::new(move |_window, cx| {
                        weak.update(cx, |view, cx| view.options_import(cx)).ok();
                    })
                },
                on_edit: {
                    let weak = weak.clone();
                    Rc::new(move |id, _window, cx| {
                        weak.update(cx, |view, cx| view.options_start_edit(id, cx))
                            .ok();
                    })
                },
                on_duplicate: {
                    let weak = weak.clone();
                    Rc::new(move |id, _window, cx| {
                        weak.update(cx, |view, cx| view.options_duplicate(id, cx))
                            .ok();
                    })
                },
                on_delete: {
                    let weak = weak.clone();
                    Rc::new(move |id, _window, cx| {
                        weak.update(cx, |view, cx| view.options_delete_confirm(id, cx))
                            .ok();
                    })
                },
                on_save: {
                    let weak = weak.clone();
                    Rc::new(move |_window, cx| {
                        weak.update(cx, |view, cx| view.options_save(cx)).ok();
                    })
                },
                on_cancel: {
                    let weak = weak.clone();
                    Rc::new(move |_window, cx| {
                        weak.update(cx, |view, cx| view.options_cancel(cx)).ok();
                    })
                },
                on_mode: {
                    let weak = weak.clone();
                    Rc::new(move |mode, _window, cx| {
                        weak.update(cx, |view, cx| view.options_set_mode(mode, cx))
                            .ok();
                    })
                },
                on_set: {
                    let weak = weak.clone();
                    Rc::new(move |key, value, _window, cx| {
                        weak.update(cx, |view, cx| view.options_set_option(key, value, cx))
                            .ok();
                    })
                },
                on_reset: {
                    let weak = weak.clone();
                    Rc::new(move |key, _window, cx| {
                        weak.update(cx, |view, cx| view.options_reset_option(key, cx))
                            .ok();
                    })
                },
                on_clear_search: {
                    let weak = weak.clone();
                    Rc::new(move |_window, cx| {
                        weak.update(cx, |view, cx| view.options_clear_search(cx))
                            .ok();
                    })
                },
            },
        }
    }
}

impl gpui::Render for SettingsView {
    fn render(&mut self, _window: &mut Window, _cx: &mut gpui::Context<Self>) -> impl IntoElement {
        render(&self.tokens, &self.state, &self.handlers, &self.version)
    }
}
