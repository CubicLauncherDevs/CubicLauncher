use std::collections::HashMap;
use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, AppContext, Div, Entity, InteractiveElement, IntoElement, MouseButton,
    ParentElement, SharedString, Stateful, Styled, Window, div, px, relative, svg,
};

use crate::components::input::{Slider, Switch, TextInput};
use crate::components::select::{Select, SelectOption};
use crate::components::textarea::TextArea;
use crate::components::{SegmentedControl, SegmentedOption};
use crate::services::i18n;
use crate::services::minecraft_options::{
    self, CREATE_PRESETS, OPTIONS, OptionCategory, OptionDef, OptionKind, parse_options,
};
use crate::services::options_profiles::OptionsProfile;
use crate::theme::Tokens;

pub struct OptionsCallbacks {
    pub on_key_value: Rc<dyn Fn(&'static str, String, &mut Window, &mut App)>,
    pub on_search: Rc<dyn Fn(String, &mut Window, &mut App)>,
    pub on_name: Rc<dyn Fn(String, &mut Window, &mut App)>,
    pub on_content: Rc<dyn Fn(String, &mut Window, &mut App)>,
}

pub struct OptionsEntities {
    pub search_input: Entity<TextInput>,
    pub name_input: Entity<TextInput>,
    pub content_area: Entity<TextArea>,
    pub sliders: HashMap<&'static str, Entity<Slider>>,
    pub selects: HashMap<&'static str, Entity<Select>>,
}

pub fn build_entities<C: AppContext>(
    cx: &mut C,
    tokens: &Tokens,
    callbacks: Rc<OptionsCallbacks>,
) -> OptionsEntities {
    let search_input = {
        let cb = callbacks.clone();
        cx.new(|cx| {
            TextInput::new(
                cx,
                tokens.clone(),
                "options-search",
                i18n::t("optionsProfiles.editor.search"),
                "",
            )
            .on_change(move |value, window, cx| (cb.on_search)(value.to_string(), window, cx))
        })
    };
    let name_input = {
        let cb = callbacks.clone();
        cx.new(|cx| {
            TextInput::new(
                cx,
                tokens.clone(),
                "options-name",
                i18n::t("optionsProfiles.namePlaceholder"),
                "",
            )
            .on_change(move |value, window, cx| (cb.on_name)(value.to_string(), window, cx))
        })
    };
    let content_area = {
        let cb = callbacks.clone();
        cx.new(|cx| {
            TextArea::new(
                cx,
                tokens.clone(),
                "options-content",
                i18n::t("optionsProfiles.contentPlaceholder"),
                "",
            )
            .height(190.0)
            .on_change(move |value, window, cx| (cb.on_content)(value.to_string(), window, cx))
        })
    };
    let mut sliders = HashMap::new();
    let mut selects = HashMap::new();
    for option in OPTIONS {
        match option.kind {
            OptionKind::Range { min, max, step, .. } => {
                let key = option.key;
                let def = option;
                let cb = callbacks.clone();
                let value = minecraft_options::range_display_value(def, None);
                let slider = cx.new(|cx| {
                    Slider::new(
                        cx,
                        tokens.clone(),
                        format!("options-range-{key}"),
                        value,
                        min,
                        max,
                        step,
                    )
                    .on_change(move |display, window, cx| {
                        let raw = minecraft_options::range_raw_value(def, display);
                        (cb.on_key_value)(key, raw, window, cx);
                    })
                });
                sliders.insert(key, slider);
            }
            OptionKind::Select { choices } => {
                let key = option.key;
                let cb = callbacks.clone();
                let options = choices
                    .iter()
                    .map(|value| {
                        SelectOption::new(*value, minecraft_options::choice_label(key, value))
                    })
                    .collect();
                let select = cx.new(|cx| {
                    Select::new(
                        cx,
                        tokens.clone(),
                        format!("options-select-{key}"),
                        option.default_raw,
                        options,
                    )
                    .compact(true)
                    .on_change(move |value, window, cx| {
                        (cb.on_key_value)(key, value.to_string(), window, cx);
                    })
                });
                selects.insert(key, select);
            }
            OptionKind::Toggle => {}
        }
    }
    OptionsEntities {
        search_input,
        name_input,
        content_area,
        sliders,
        selects,
    }
}

pub fn refresh_language(entities: &OptionsEntities, cx: &mut App) {
    for option in OPTIONS {
        if let OptionKind::Select { choices } = option.kind {
            let Some(select) = entities.selects.get(option.key).cloned() else {
                continue;
            };
            let options = choices
                .iter()
                .map(|value| {
                    SelectOption::new(*value, minecraft_options::choice_label(option.key, value))
                })
                .collect();
            select.update(cx, |select, cx| select.set_options(options, cx));
        }
    }
    entities.search_input.update(cx, |input, cx| {
        input.set_placeholder(i18n::t("optionsProfiles.editor.search"), cx)
    });
    entities.name_input.update(cx, |input, cx| {
        input.set_placeholder(i18n::t("optionsProfiles.namePlaceholder"), cx)
    });
    entities.content_area.update(cx, |area, cx| {
        area.set_placeholder(i18n::t("optionsProfiles.contentPlaceholder"), cx)
    });
}

#[derive(Clone)]
pub struct OptionsEditor {
    pub id: Option<String>,
    pub name: String,
    pub content: String,
    pub mode: &'static str,
}

pub struct OptionsProfilesState {
    pub profiles: Vec<OptionsProfile>,
    pub loaded: bool,
    pub loading: bool,
    pub busy: bool,
    pub notice: String,
    pub error: String,
    pub editing: Option<OptionsEditor>,
    pub search_text: String,
    pub entities: OptionsEntities,
}

pub struct OptionsHandlers {
    pub on_new: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_preset: Rc<dyn Fn(&'static str, &mut Window, &mut App)>,
    pub on_import: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_edit: Rc<dyn Fn(String, &mut Window, &mut App)>,
    pub on_duplicate: Rc<dyn Fn(String, &mut Window, &mut App)>,
    pub on_delete: Rc<dyn Fn(String, &mut Window, &mut App)>,
    pub on_save: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_cancel: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_mode: Rc<dyn Fn(&'static str, &mut Window, &mut App)>,
    pub on_set: Rc<dyn Fn(&'static str, String, &mut Window, &mut App)>,
    pub on_reset: Rc<dyn Fn(&'static str, &mut Window, &mut App)>,
    pub on_clear_search: Rc<dyn Fn(&mut Window, &mut App)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OptionsButtonKind {
    Primary,
    Secondary,
    Danger,
}

fn button(
    tokens: &Tokens,
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    icon: Option<&'static str>,
    kind: OptionsButtonKind,
    disabled: bool,
    handler: Rc<dyn Fn(&mut Window, &mut App)>,
) -> Stateful<Div> {
    let text_color = match kind {
        OptionsButtonKind::Primary => tokens.accent,
        OptionsButtonKind::Secondary | OptionsButtonKind::Danger => tokens.text_primary,
    };
    let border_color = match kind {
        OptionsButtonKind::Primary => tokens.accent_rgb.with_alpha(0.35),
        _ => tokens.border,
    };
    let hover_bg = match kind {
        OptionsButtonKind::Primary => tokens.accent_rgb.with_alpha(0.08),
        _ => tokens.surface_hover,
    };
    let hover_border = match kind {
        OptionsButtonKind::Danger => tokens.error,
        OptionsButtonKind::Primary => tokens.accent,
        OptionsButtonKind::Secondary => tokens.accent,
    };
    let hover_text = match kind {
        OptionsButtonKind::Danger => tokens.error,
        _ => tokens.text_primary,
    };
    let id: SharedString = id.into();
    let mut button = div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(8.0))
        .px(px(12.0))
        .py(px(8.0))
        .rounded(tokens.radius_sm)
        .border_1()
        .border_color(border_color)
        .bg(tokens.bg_input)
        .text_size(px(12.48))
        .font(tokens.font(gpui::FontWeight::NORMAL))
        .text_color(text_color);
    if let Some(icon) = icon {
        button = button.child(svg().path(icon).size(px(15.0)).text_color(text_color));
    }
    button = button.child(label.into());
    if disabled {
        button.opacity(tokens.disabled_opacity).cursor_not_allowed()
    } else {
        button
            .cursor_pointer()
            .hover(move |style| {
                style
                    .bg(hover_bg)
                    .border_color(hover_border)
                    .text_color(hover_text)
            })
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                handler(window, cx);
            })
    }
}

fn small_icon_button(
    tokens: &Tokens,
    id: SharedString,
    icon: &'static str,
    size: f32,
    color: gpui::Hsla,
    hover_color: gpui::Hsla,
    hover_border: Option<gpui::Hsla>,
    handler: Rc<dyn Fn(&mut Window, &mut App)>,
) -> AnyElement {
    let hover_bg = tokens.surface_hover;
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .size(px(size))
        .rounded(tokens.radius_sm)
        .border_1()
        .border_color(gpui::hsla(0.0, 0.0, 0.0, 0.0))
        .text_color(color)
        .cursor_pointer()
        .hover(move |style| {
            let style = style.bg(hover_bg).text_color(hover_color);
            match hover_border {
                Some(border) => style.border_color(border),
                None => style,
            }
        })
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
            cx.stop_propagation();
            handler(window, cx);
        })
        .child(svg().path(icon).size(px(13.0)).text_color(color))
        .into_any_element()
}

fn default_pill(tokens: &Tokens) -> AnyElement {
    div()
        .px(px(7.0))
        .py(px(1.0))
        .rounded(tokens.radius_pill)
        .border_1()
        .border_dashed()
        .border_color(tokens.border)
        .text_size(px(10.88))
        .text_color(tokens.text_muted)
        .child(i18n::t("optionsProfiles.editor.default"))
        .into_any_element()
}

fn value_pill(tokens: &Tokens, value: String) -> AnyElement {
    div()
        .min_w(px(40.0))
        .px(px(8.0))
        .py(px(2.0))
        .rounded(tokens.radius_pill)
        .border_1()
        .border_color(tokens.border)
        .bg(tokens.surface_selected)
        .text_size(px(12.0))
        .font(tokens.font(gpui::FontWeight(600.0)))
        .text_color(tokens.text_primary)
        .text_center()
        .child(value)
        .into_any_element()
}

fn render_field(
    tokens: &Tokens,
    option: &'static OptionDef,
    values: &HashMap<String, String>,
    entities: &OptionsEntities,
    handlers: &OptionsHandlers,
) -> AnyElement {
    let present = values.contains_key(option.key);
    let raw = values
        .get(option.key)
        .cloned()
        .unwrap_or_else(|| option.default_raw.to_string());
    let can_reset = present && raw != option.default_raw;
    let label = minecraft_options::field_label(option.key);
    let reset = {
        let handler = handlers.on_reset.clone();
        let key = option.key;
        move || {
            let handler = handler.clone();
            small_icon_button(
                tokens,
                SharedString::from(format!("options-reset-{}", key)),
                "icons/ui/refresh.svg",
                22.0,
                tokens.text_muted,
                tokens.text_primary,
                Some(tokens.border),
                Rc::new(move |window, cx| handler(key, window, cx)),
            )
        }
    };

    match option.kind {
        OptionKind::Toggle => {
            let checked = raw == "true";
            let on_set = handlers.on_set.clone();
            let key = option.key;
            let switch = Switch::new(SharedString::from(format!("options-switch-{key}")), checked)
                .on_toggle(move |next, window, cx| {
                    on_set(
                        key,
                        if next { "true" } else { "false" }.to_string(),
                        window,
                        cx,
                    );
                })
                .render(tokens);
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .min_h(px(22.0))
                        .child(
                            div()
                                .text_size(px(12.8))
                                .text_color(tokens.text_secondary)
                                .child(label),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .flex_shrink_0()
                                .when(!present, |this| this.child(default_pill(tokens)))
                                .when(can_reset, |this| this.child(reset()))
                                .child(switch),
                        ),
                )
                .into_any_element()
        }
        OptionKind::Range { .. } => {
            let display = minecraft_options::range_display_value(option, Some(&raw));
            let formatted = minecraft_options::format_range_value(option, display);
            let slider = entities.sliders.get(option.key).cloned();
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .min_w(px(0.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .min_h(px(22.0))
                        .child(
                            div()
                                .text_size(px(12.8))
                                .text_color(tokens.text_secondary)
                                .child(label),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .flex_shrink_0()
                                .when(!present, |this| this.child(default_pill(tokens)))
                                .when(can_reset, |this| this.child(reset()))
                                .child(value_pill(tokens, formatted)),
                        ),
                )
                .when_some(slider, |this, slider| this.child(slider))
                .into_any_element()
        }
        OptionKind::Select { .. } => {
            let select = entities.selects.get(option.key).cloned();
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .min_w(px(0.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(10.0))
                        .min_h(px(22.0))
                        .child(
                            div()
                                .text_size(px(12.8))
                                .text_color(tokens.text_secondary)
                                .child(label),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .flex_shrink_0()
                                .when(!present, |this| this.child(default_pill(tokens)))
                                .when(can_reset, |this| this.child(reset())),
                        ),
                )
                .when_some(select, |this, select| {
                    this.child(
                        div()
                            .w_full()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .child(select),
                    )
                })
                .into_any_element()
        }
    }
}

pub fn render(
    tokens: &Tokens,
    state: &OptionsProfilesState,
    handlers: &OptionsHandlers,
) -> AnyElement {
    let mut root = div().flex().flex_col().gap(px(12.0)).w_full();

    root = root.child(
        div()
            .text_size(px(12.8))
            .line_height(px(19.2))
            .text_color(tokens.text_secondary)
            .child(i18n::t("optionsProfiles.description")),
    );

    let on_new = handlers.on_new.clone();
    let on_import = handlers.on_import.clone();
    root = root.child(
        div()
            .flex()
            .flex_wrap()
            .gap(px(8.0))
            .child(button(
                tokens,
                "options-new",
                i18n::t("optionsProfiles.newProfile"),
                Some("icons/nav/create.svg"),
                OptionsButtonKind::Primary,
                state.busy,
                Rc::new(move |window, cx| on_new(window, cx)),
            ))
            .child(button(
                tokens,
                "options-import",
                i18n::t("optionsProfiles.importFromFile"),
                Some("icons/ui/download.svg"),
                OptionsButtonKind::Secondary,
                state.busy,
                Rc::new(move |window, cx| on_import(window, cx)),
            )),
    );

    if !state.notice.is_empty() {
        root = root.child(
            div()
                .text_size(px(12.0))
                .text_color(tokens.accent)
                .child(state.notice.clone()),
        );
    }
    if !state.error.is_empty() {
        root = root.child(
            div()
                .text_size(px(12.0))
                .line_height(px(17.4))
                .text_color(tokens.error)
                .child(state.error.clone()),
        );
    }

    if state.editing.is_none() {
        let mut chips = Vec::new();
        for preset in CREATE_PRESETS {
            let on_preset = handlers.on_preset.clone();
            let id = preset;
            let hover_border = tokens.accent;
            let hover_text = tokens.text_primary;
            let text_color = tokens.text_secondary;
            let border = tokens.border;
            let mut chip = div()
                .id(SharedString::from(format!("options-preset-{preset}")))
                .px(px(12.0))
                .py(px(6.0))
                .rounded(tokens.radius_pill)
                .border_1()
                .border_dashed()
                .border_color(border)
                .text_size(px(12.0))
                .text_color(text_color)
                .child(minecraft_options::preset_name(preset));
            if state.busy {
                chip = chip.opacity(tokens.disabled_opacity).cursor_not_allowed();
            } else {
                chip = chip
                    .cursor_pointer()
                    .hover(move |style| style.border_color(hover_border).text_color(hover_text))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                        cx.stop_propagation();
                        on_preset(id, window, cx);
                    });
            }
            chips.push(chip.into_any_element());
        }
        root = root.child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(11.52))
                        .text_color(tokens.text_secondary)
                        .child(i18n::t("optionsProfiles.presetsLabel")),
                )
                .child(div().flex().flex_wrap().gap(px(6.0)).children(chips)),
        );
    }

    if state.loading && state.profiles.is_empty() {
        let block = tokens.text_secondary.opacity(0.14);
        root = root.child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .children((0..4).map(|_| {
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(12.0))
                        .p(px(12.0))
                        .rounded(tokens.radius_sm)
                        .border_1()
                        .border_color(tokens.border)
                        .bg(tokens.bg_input)
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(5.0))
                                .flex_1()
                                .child(
                                    div()
                                        .h(px(10.0))
                                        .w(relative(0.42))
                                        .rounded(tokens.radius_sm)
                                        .bg(block),
                                )
                                .child(
                                    div()
                                        .h(px(8.0))
                                        .w(relative(0.26))
                                        .rounded(tokens.radius_sm)
                                        .bg(block),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(6.0))
                                .child(div().size(px(28.0)).rounded(tokens.radius_sm).bg(block))
                                .child(div().size(px(28.0)).rounded(tokens.radius_sm).bg(block))
                                .child(div().size(px(28.0)).rounded(tokens.radius_sm).bg(block)),
                        )
                        .into_any_element()
                })),
        );
    } else if state.profiles.is_empty() && state.editing.is_none() {
        root = root.child(
            div()
                .text_size(px(12.8))
                .text_color(tokens.text_secondary)
                .child(i18n::t("optionsProfiles.empty")),
        );
    }

    if !state.profiles.is_empty() {
        let items = state.profiles.iter().map(|profile| {
            let count = parse_options(&profile.content)
                .keys()
                .filter(|key| minecraft_options::option_by_key(key).is_some())
                .count();
            let mut meta = i18n::t_params(
                "optionsProfiles.optionCount",
                &[("count", &count.to_string())],
            );
            if profile.updated_at > 0 {
                meta.push_str(&format!(" · {}", format_date(profile.updated_at)));
            }
            let duplicate = handlers.on_duplicate.clone();
            let edit = handlers.on_edit.clone();
            let delete = handlers.on_delete.clone();
            let dup_id = profile.id.clone();
            let edit_id = profile.id.clone();
            let delete_id = profile.id.clone();
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .p(px(12.0))
                .rounded(tokens.radius_sm)
                .border_1()
                .border_color(tokens.border)
                .bg(tokens.bg_input)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .flex_1()
                        .min_w(px(120.0))
                        .child(
                            div()
                                .text_size(px(12.8))
                                .font(tokens.font(gpui::FontWeight::SEMIBOLD))
                                .text_color(tokens.text_primary)
                                .child(profile.name.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(11.52))
                                .text_color(tokens.text_muted)
                                .child(meta),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .justify_end()
                        .gap(px(6.0))
                        .flex_shrink_0()
                        .child(button(
                            tokens,
                            SharedString::from(format!("options-dup-{}", profile.id)),
                            i18n::t("optionsProfiles.duplicate"),
                            None,
                            OptionsButtonKind::Secondary,
                            state.busy,
                            Rc::new(move |window, cx| duplicate(dup_id.clone(), window, cx)),
                        ))
                        .child(button(
                            tokens,
                            SharedString::from(format!("options-edit-{}", profile.id)),
                            i18n::t("common.edit"),
                            None,
                            OptionsButtonKind::Secondary,
                            state.busy,
                            Rc::new(move |window, cx| edit(edit_id.clone(), window, cx)),
                        ))
                        .child(button(
                            tokens,
                            SharedString::from(format!("options-delete-{}", profile.id)),
                            i18n::t("optionsProfiles.delete"),
                            None,
                            OptionsButtonKind::Danger,
                            state.busy,
                            Rc::new(move |window, cx| delete(delete_id.clone(), window, cx)),
                        )),
                )
                .into_any_element()
        });
        root = root.child(div().flex().flex_col().gap(px(8.0)).children(items));
    }

    if let Some(editor) = state.editing.as_ref() {
        let mut card = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .w_full()
            .p(px(12.0))
            .rounded(tokens.radius_sm)
            .border_1()
            .border_color(tokens.border);

        card = card.child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(11.52))
                        .text_color(tokens.text_secondary)
                        .child(i18n::t("optionsProfiles.name")),
                )
                .child(
                    div()
                        .w_full()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(state.entities.name_input.clone()),
                ),
        );

        let mode_handler = handlers.on_mode.clone();
        card = card.child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .text_size(px(11.52))
                        .text_color(tokens.text_secondary)
                        .child(i18n::t("optionsProfiles.editor.title")),
                )
                .child(
                    div().min_w(px(200.0)).flex_1().child(
                        SegmentedControl::new(
                            "options-editor-mode",
                            editor.mode,
                            vec![
                                SegmentedOption::new(
                                    "visual",
                                    i18n::t("optionsProfiles.editor.visual"),
                                ),
                                SegmentedOption::new(
                                    "advanced",
                                    i18n::t("optionsProfiles.editor.advanced"),
                                ),
                            ],
                        )
                        .disabled(state.busy)
                        .on_change(move |value, _event, window, cx| {
                            let mode = if value.as_ref() == "advanced" {
                                "advanced"
                            } else {
                                "visual"
                            };
                            mode_handler(mode, window, cx);
                        })
                        .render(tokens),
                    ),
                ),
        );

        if editor.mode == "advanced" {
            card = card.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(11.52))
                            .text_color(tokens.text_secondary)
                            .child(i18n::t("optionsProfiles.content")),
                    )
                    .child(
                        div()
                            .w_full()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .child(state.entities.content_area.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(11.2))
                            .line_height(px(16.0))
                            .text_color(tokens.text_muted)
                            .child(i18n::t("optionsProfiles.editor.advancedHint")),
                    ),
            );
        } else {
            let query = state.search_text.trim().to_lowercase();
            let clear = handlers.on_clear_search.clone();
            let mut search_box = div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .h(px(36.0))
                .px(px(10.0))
                .rounded(tokens.radius_sm)
                .border_1()
                .border_color(tokens.border)
                .bg(tokens.bg_input)
                .child(
                    svg()
                        .path("icons/ui/search.svg")
                        .size(px(15.0))
                        .text_color(tokens.text_muted),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .child(state.entities.search_input.clone()),
                );
            if !state.search_text.is_empty() {
                search_box = search_box.child(small_icon_button(
                    tokens,
                    "options-search-clear".into(),
                    "icons/ui/close.svg",
                    22.0,
                    tokens.text_muted,
                    tokens.text_primary,
                    Some(tokens.border),
                    Rc::new(move |window, cx| clear(window, cx)),
                ));
            }
            card = card.child(search_box);

            let values = parse_options(&editor.content);
            let advanced_count = minecraft_options::count_advanced_options(&editor.content);
            if advanced_count > 0 {
                card = card.child(
                    div()
                        .p(px(8.0))
                        .px(px(10.0))
                        .rounded(tokens.radius_sm)
                        .border_1()
                        .border_color(tokens.border)
                        .bg(tokens.bg_input)
                        .text_size(px(11.52))
                        .line_height(px(17.28))
                        .text_color(tokens.text_muted)
                        .child(i18n::t_params(
                            "optionsProfiles.editor.preserved",
                            &[("count", &advanced_count.to_string())],
                        )),
                );
            }

            let mut categories = Vec::new();
            for category in OptionCategory::ALL {
                let category_matches =
                    !query.is_empty() && category.label().to_lowercase().contains(&query);
                let filtered: Vec<&'static OptionDef> = OPTIONS
                    .iter()
                    .filter(|option| option.category == category)
                    .filter(|option| {
                        query.is_empty()
                            || category_matches
                            || option.key.to_lowercase().contains(&query)
                            || minecraft_options::field_label(option.key)
                                .to_lowercase()
                                .contains(&query)
                    })
                    .collect();
                if filtered.is_empty() {
                    continue;
                }
                let fields = filtered
                    .iter()
                    .map(|option| render_field(tokens, option, &values, &state.entities, handlers))
                    .collect::<Vec<_>>();
                categories.push(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .p(px(14.0))
                        .pt(px(12.0))
                        .rounded(tokens.radius_sm)
                        .border_1()
                        .border_color(tokens.border)
                        .bg(tokens.bg_input)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .pb(px(8.0))
                                .border_b_1()
                                .border_color(tokens.border)
                                .child(div().size(px(6.0)).rounded_full().bg(tokens.accent))
                                .child(
                                    div()
                                        .text_size(px(11.52))
                                        .font(tokens.font(gpui::FontWeight::BOLD))
                                        .text_color(tokens.accent)
                                        .child(category.label()),
                                )
                                .child(
                                    div()
                                        .ml_auto()
                                        .text_size(px(10.88))
                                        .text_color(tokens.text_muted)
                                        .child(filtered.len().to_string()),
                                ),
                        )
                        .children(fields)
                        .into_any_element(),
                );
            }
            if categories.is_empty() {
                categories.push(
                    div()
                        .p(px(8.0))
                        .px(px(10.0))
                        .rounded(tokens.radius_sm)
                        .border_1()
                        .border_color(tokens.border)
                        .bg(tokens.bg_input)
                        .text_size(px(11.52))
                        .line_height(px(17.28))
                        .text_color(tokens.text_muted)
                        .child(i18n::t_params(
                            "optionsProfiles.editor.noResults",
                            &[("query", state.search_text.trim())],
                        ))
                        .into_any_element(),
                );
            }
            card = card.child(div().flex().flex_col().gap(px(14.0)).children(categories));
        }

        let save = handlers.on_save.clone();
        let cancel = handlers.on_cancel.clone();
        card = card.child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(8.0))
                .child(button(
                    tokens,
                    "options-save",
                    if editor.id.is_some() {
                        i18n::t("optionsProfiles.save")
                    } else {
                        i18n::t("optionsProfiles.create")
                    },
                    None,
                    OptionsButtonKind::Primary,
                    state.busy,
                    Rc::new(move |window, cx| save(window, cx)),
                ))
                .child(button(
                    tokens,
                    "options-cancel",
                    i18n::t("common.cancel"),
                    None,
                    OptionsButtonKind::Secondary,
                    state.busy,
                    Rc::new(move |window, cx| cancel(window, cx)),
                )),
        );
        root = root.child(card);
    }

    root.into_any_element()
}

fn format_date(seconds: u64) -> String {
    let Some(datetime) = chrono::DateTime::from_timestamp(seconds as i64, 0) else {
        return String::new();
    };
    datetime
        .with_timezone(&chrono::Local)
        .format("%d/%m/%Y %H:%M")
        .to_string()
}
