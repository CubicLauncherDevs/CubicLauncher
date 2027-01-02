use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::{
    Animation, AnimationExt, AnyElement, ElementId, Entity, Hsla, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, ObjectFit, ParentElement, SharedString, SpringAnimation,
    SpringConfig, StatefulInteractiveElement, Styled, StyledImage, Transformation, div, img,
    percentage, px, relative, svg,
};

use crate::components::cubic_bezier;
use crate::components::input::TextInput;
use crate::components::select::Select;
use crate::services::modrinth::{ModrinthProject, ModrinthVersion};
use crate::theme::Tokens;
use crate::views::edit_instance::INSTANCE_LOGOS;
use crate::views::modrinth_panel::{ModrinthPanelHandlers, ModrinthPanelState};

use crate::callbacks::*;
use crate::services::curseforge::{CurseForgeFile, CurseForgeProject};
use crate::services::i18n;

#[derive(Clone, Debug, Default)]
pub struct LocalPackInfo {
    pub name: String,
    pub version: String,
    pub author: Option<String>,
    pub summary: Option<String>,
    pub icon: Option<String>,
    pub minecraft_version: Option<String>,
    pub loader: Option<String>,
    pub loader_version: Option<String>,
    pub format: String,
    pub file_count: usize,
}

#[derive(Clone, Debug, Default)]
pub struct InstanceImportData {
    pub file_path: Option<String>,
    pub format_name: String,
    pub minecraft_version: Option<String>,
    pub loader: Option<String>,
    pub loader_version: Option<String>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct MigrationRow {
    pub id: String,
    pub name: String,
    pub mc_version: Option<String>,
    pub loader: Option<String>,
    pub loader_version: Option<String>,
    pub source: String,
    pub selected: bool,
    pub target_name: String,
    pub error: Option<String>,
    pub reinstalls_components: bool,
    pub shared_directory: bool,
}

impl MigrationRow {
    pub fn is_selectable(&self) -> bool {
        self.error.is_none() && self.mc_version.is_some()
    }
}

#[derive(Clone, Debug, Default)]
pub struct MigrationProgress {
    pub index: usize,
    pub count: usize,
    pub name: String,
    pub phase: String,
    pub percent: u8,
    pub file: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct MigrationResultItem {
    pub id: String,
    pub name: String,
    pub status: String,
    pub error: Option<String>,
}

pub struct CreateInstanceState<'a> {
    pub name: &'a Entity<TextInput>,
    pub name_error: Option<&'a str>,
    /// True when the trimmed name and the selected version are valid for manual creation.
    pub can_create: bool,
    pub loader: &'a str,
    pub version_loading: bool,
    pub only_installed: bool,
    pub icon: Option<&'a str>,
    /// Uploaded icon path, shown instead of the preset icon when present.
    pub custom_icon: Option<&'a str>,
    pub icon_picker_open: bool,
    pub mc_select: &'a Entity<Select>,
    pub loader_select: &'a Entity<Select>,
    pub busy: bool,
    pub error: Option<&'a str>,
    /// One of `choose`, `manual`, `pack`, `instance`, `migration`.
    pub mode: &'a str,
    /// Inner tab; `manual` for manual mode, or `modrinth`, `curseforge`, `local` for pack mode.
    pub tab: &'a str,
    pub modrinth_query: &'a Entity<TextInput>,
    pub modrinth_version_select: &'a Entity<Select>,
    pub modpack_custom_name: &'a Entity<TextInput>,
    pub pack_needs_custom_name: bool,
    pub pack_custom_name_valid: bool,
    pub pack_custom_name_error: Option<&'a str>,
    pub modrinth_readme: Option<&'a str>,
    pub modrinth_readme_loading: bool,
    pub modrinth_readme_images:
        &'a std::collections::HashMap<String, std::sync::Arc<gpui::RenderImage>>,
    pub modrinth_results: &'a [ModrinthProject],
    pub modrinth_selected_project: Option<&'a str>,
    pub modrinth_versions: &'a [ModrinthVersion],
    pub modrinth_selected_version: Option<&'a str>,
    pub modrinth_loading: bool,
    pub modrinth_versions_loading: bool,
    pub modrinth_busy: bool,
    pub modrinth_error: Option<&'a str>,
    pub curseforge_query: &'a Entity<TextInput>,
    pub curseforge_version_select: &'a Entity<Select>,
    pub curseforge_results: &'a [CurseForgeProject],
    pub curseforge_selected_project: Option<&'a str>,
    pub curseforge_versions: &'a [CurseForgeFile],
    pub curseforge_selected_version: Option<&'a str>,
    pub curseforge_loading: bool,
    pub curseforge_versions_loading: bool,
    pub curseforge_busy: bool,
    pub curseforge_error: Option<&'a str>,
    pub curseforge_description: Option<&'a str>,
    pub curseforge_description_loading: bool,
    pub curseforge_description_images:
        &'a std::collections::HashMap<String, std::sync::Arc<gpui::RenderImage>>,
    pub local_pack_name: &'a Entity<TextInput>,
    pub local_pack_name_valid: bool,
    pub local_pack_path: Option<&'a str>,
    pub local_pack_info: Option<&'a LocalPackInfo>,
    pub local_pack_parsing: bool,
    pub instance_import: Option<&'a InstanceImportData>,
    pub instance_name: &'a Entity<TextInput>,
    pub instance_name_valid: bool,
    pub instance_import_loading: bool,
    pub migration_provider: &'a str,
    pub migration_token_present: bool,
    pub migration_names_valid: bool,
    pub migration_rows: &'a [MigrationRow],
    pub migration_name_inputs: &'a std::collections::HashMap<String, Entity<TextInput>>,
    pub migration_issues: &'a [String],
    pub migration_scanned: bool,
    pub migration_scanning: bool,
    pub migration_importing: bool,
    pub migration_cancelling: bool,
    pub migration_location: Option<&'a str>,
    pub migration_progress: Option<&'a MigrationProgress>,
    pub migration_results: &'a [MigrationResultItem],
    pub migration_can_import: bool,
}

pub struct CreateInstanceHandlers {
    pub on_close: Callback,
    /// `manual` also selects the manual tab; `pack` also selects the modrinth tab; `choose` clears the step error.
    pub on_select_mode: Callback1<String>,
    pub on_tab: Callback1<String>,
    pub on_select_loader: Callback1<String>,
    pub on_toggle_only_installed: Callback1<bool>,
    pub on_select_icon: Callback1<Option<String>>,
    /// Only toggles the inline icon picker; the view also calls it after selecting or uploading an icon.
    pub on_toggle_icon_picker: Callback,
    pub on_upload_icon: Callback,
    pub on_create: Callback,
    /// Opens the file dialog for `.mrpack`/`.zip`, parses it, and fills `local_pack_*`.
    pub on_import_mrpack: Callback,
    pub on_mrpack_confirm: Callback,
    /// Opens the file dialog for `.zip`, detects the instance, and fills `instance_import`.
    pub on_import_instance: Callback,
    pub on_instance_confirm: Callback,
    pub on_instance_cancel: Callback,
    pub on_modrinth_search: Callback,
    pub on_modrinth_select_project: Callback1<String>,
    pub on_modrinth_select_version: Callback1<String>,
    pub on_modrinth_install: Callback,
    pub on_modrinth_confirm_custom_name: Callback,
    pub on_modrinth_cancel_custom_name: Callback,
    pub on_modrinth_back: Callback,
    pub on_curseforge_search: Callback,
    pub on_curseforge_select_project: Callback1<String>,
    pub on_curseforge_select_version: Callback1<String>,
    pub on_curseforge_install: Callback,
    pub on_curseforge_confirm_custom_name: Callback,
    pub on_curseforge_cancel_custom_name: Callback,
    pub on_curseforge_back: Callback,
    pub on_migrate_provider: Callback1<String>,
    pub on_migrate_detect: Callback,
    pub on_migrate_browse: Callback,
    pub on_migrate_toggle: Callback1<String>,
    pub on_migrate_toggle_all: Callback,
    pub on_migrate_import: Callback,
    pub on_migrate_cancel: Callback,
    pub on_migrate_done: Callback,
}

const LOADERS: [(&str, &str, &str); 6] = [
    ("vanilla", "Vanilla", "images/instances/vanilla.png"),
    ("fabric", "Fabric", "images/instances/fabric.png"),
    ("forge", "Forge", "images/instances/forge.png"),
    ("neoforge", "NeoForge", "images/instances/neoforged.png"),
    ("quilt", "Quilt", "images/instances/quilt.png"),
    ("optifine", "OptiFine", "images/instances/optifine.png"),
];

fn asset_src(icon: &str) -> String {
    if let Some(rest) = icon.strip_prefix('/')
        && (rest.starts_with("images/") || rest.starts_with("icons/"))
    {
        return rest.to_string();
    }
    icon.to_string()
}

fn icon(path: &'static str, size: f32, color: Hsla) -> AnyElement {
    svg()
        .path(path)
        .size(px(size))
        .text_color(color)
        .into_any_element()
}

fn spinner(color: Hsla, size: f32, id: &'static str) -> AnyElement {
    svg()
        .path("icons/ui/loader.svg")
        .size(px(size))
        .text_color(color)
        .with_animation(
            id,
            Animation::new(Duration::from_millis(700)).repeat_synced(),
            |svg, delta| svg.with_transformation(Transformation::rotate(percentage(delta))),
        )
        .into_any_element()
}

fn primary_button(
    tokens: &Tokens,
    id: impl Into<SharedString>,
    disabled: bool,
) -> gpui::Stateful<gpui::Div> {
    let button = div()
        .id(ElementId::Name(id.into()))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .px(tokens.button_padding_x)
        .py(tokens.button_padding_y)
        .rounded(tokens.radius_sm)
        .bg(tokens.accent)
        .text_size(tokens.font_size_sm)
        .font(tokens.font(tokens.font_weight_bold))
        .text_color(tokens.accent_text);
    if disabled {
        button.opacity(tokens.disabled_opacity).cursor_not_allowed()
    } else {
        button
            .cursor_pointer()
            .hover(|style| style.bg(tokens.accent_hover))
    }
}

fn secondary_button(
    tokens: &Tokens,
    id: impl Into<SharedString>,
    disabled: bool,
) -> gpui::Stateful<gpui::Div> {
    let button = div()
        .id(ElementId::Name(id.into()))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .px(tokens.button_padding_x)
        .py(tokens.button_padding_y)
        .rounded(tokens.radius_sm)
        .border_1()
        .border_color(tokens.border)
        .bg(gpui::hsla(0.0, 0.0, 0.0, 0.0))
        .text_size(tokens.font_size_sm)
        .font(tokens.font(tokens.font_weight_medium))
        .text_color(tokens.text_secondary);
    if disabled {
        button.opacity(tokens.disabled_opacity).cursor_not_allowed()
    } else {
        button.cursor_pointer().hover(|style| {
            style
                .bg(tokens.bg_item_active)
                .text_color(tokens.text_primary)
        })
    }
}

fn field_label(tokens: &Tokens, text: impl Into<SharedString>) -> gpui::Div {
    let text: SharedString = text.into();
    div()
        .mb(px(5.0))
        .text_size(px(9.8))
        .font(tokens.font(gpui::FontWeight(600.0)))
        .text_color(tokens.text_secondary)
        .child(text)
}

fn error_banner(tokens: &Tokens, message: &str) -> AnyElement {
    div()
        .w_full()
        .p(px(10.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(tokens.error_rgb.with_alpha(0.2))
        .bg(tokens.error_rgb.with_alpha(0.1))
        .text_size(px(11.2))
        .font(tokens.font(gpui::FontWeight(500.0)))
        .text_color(tokens.error)
        .text_center()
        .child(message.to_string())
        .into_any_element()
}

fn animate_step(mode: &str, tab: &str, content: AnyElement, min_height: f32) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .w_full()
        .min_h(px(min_height))
        .child(content)
        .with_animation(
            ElementId::Name(SharedString::from(format!("create-step-{mode}:{tab}"))),
            Animation::new(Duration::from_millis(220))
                .with_easing(|t| cubic_bezier(t, 0.25, 0.1, 0.25, 1.0)),
            move |this, progress| {
                let t = progress.clamp(0.0, 1.0);
                this.opacity(t).relative().top(px(8.0 * (1.0 - t)))
            },
        )
        .into_any_element()
}

fn render_choose(tokens: &Tokens, handlers: &CreateInstanceHandlers) -> AnyElement {
    let choice_card = |mode: &'static str,
                       icon_path: &'static str,
                       icon_size: f32,
                       title: &'static str,
                       description: &'static str| {
        let handler = handlers.on_select_mode.clone();
        div()
            .id(SharedString::from(format!("create-choice-{mode}")))
            .flex()
            .flex_col()
            .gap(px(16.0))
            .p(px(20.0))
            .min_w(px(0.0))
            .rounded(tokens.radius_lg)
            .border_1()
            .border_color(tokens.border)
            .bg(tokens.bg_card)
            .text_color(tokens.text_primary)
            .cursor_pointer()
            .hover(|style| style.border_color(tokens.accent).bg(tokens.bg_item_active))
            .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                handler(mode.to_string(), window, cx);
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(44.0))
                            .rounded(tokens.radius)
                            .border_1()
                            .border_color(tokens.accent_rgb.with_alpha(0.15))
                            .bg(tokens.accent_rgb.with_alpha(0.07))
                            .text_color(tokens.accent)
                            .child(icon(icon_path, icon_size, tokens.accent)),
                    )
                    .child(icon("icons/ui/chevron-right.svg", 18.0, tokens.text_muted)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .min_w(px(0.0))
                    .child(
                        div()
                            .text_size(px(12.6))
                            .font(tokens.font(gpui::FontWeight(600.0)))
                            .text_color(tokens.text_primary)
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(10.92))
                            .line_height(px(16.4))
                            .text_color(tokens.text_secondary)
                            .child(description),
                    ),
            )
            .into_any_element()
    };

    let import_choice = |mode: &'static str,
                         icon_path: &'static str,
                         title: &'static str,
                         description: &'static str| {
        let handler = handlers.on_select_mode.clone();
        div()
            .id(SharedString::from(format!("create-import-choice-{mode}")))
            .flex()
            .items_center()
            .gap(px(10.0))
            .p(px(12.0))
            .min_w(px(0.0))
            .rounded(tokens.radius_lg)
            .border_1()
            .border_color(tokens.border)
            .bg(gpui::hsla(0.0, 0.0, 0.0, 0.0))
            .text_color(tokens.text_primary)
            .cursor_pointer()
            .hover(|style| style.border_color(tokens.accent).bg(tokens.bg_item_active))
            .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                handler(mode.to_string(), window, cx);
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(32.0))
                    .flex_shrink_0()
                    .text_color(tokens.text_secondary)
                    .child(icon(icon_path, 20.0, tokens.text_secondary)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .flex_1()
                    .min_w(px(0.0))
                    .child(
                        div()
                            .text_size(px(10.92))
                            .font(tokens.font(gpui::FontWeight(600.0)))
                            .text_color(tokens.text_primary)
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(9.8))
                            .text_color(tokens.text_secondary)
                            .child(description),
                    ),
            )
            .child(icon("icons/ui/chevron-right.svg", 16.0, tokens.text_muted))
            .into_any_element()
    };

    div()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .w_full()
        .child(
            div()
                .grid()
                .grid_cols(2)
                .gap(px(16.0))
                .w_full()
                .child(choice_card(
                    "manual",
                    "icons/nav/create.svg",
                    24.0,
                    "Desde cero",
                    "Elige Minecraft y el cargador para crear tu propia instancia.",
                ))
                .child(choice_card(
                    "pack",
                    "icons/instance/puzzle.svg",
                    24.0,
                    "Basada en modpack",
                    "Explora Modrinth, CurseForge o importa un archivo local.",
                )),
        )
        .child(
            div()
                .grid()
                .grid_cols(2)
                .gap(px(10.0))
                .w_full()
                .pt(px(16.0))
                .border_t_1()
                .border_color(tokens.border)
                .child(import_choice(
                    "instance",
                    "icons/instance/folder.svg",
                    "Importar instancia",
                    "Desde un archivo .zip",
                ))
                .child(import_choice(
                    "migration",
                    "icons/ui/copy.svg",
                    "Migrar",
                    "Desde otro launcher",
                )),
        )
        .into_any_element()
}

fn render_icon_picker(
    tokens: &Tokens,
    state: &CreateInstanceState,
    handlers: &CreateInstanceHandlers,
) -> AnyElement {
    let logos = INSTANCE_LOGOS.into_iter().map(|file| {
        let value = format!("/images/instances/{file}");
        let selected = state.icon == Some(value.as_str());
        let select = handlers.on_select_icon.clone();
        let toggle = handlers.on_toggle_icon_picker.clone();
        let value_for_click = value.clone();
        div()
            .id(SharedString::from(format!("create-icon-{file}")))
            .flex()
            .items_center()
            .justify_center()
            .size(px(48.0))
            .p(px(8.0))
            .rounded(tokens.radius_sm)
            .border_1()
            .border_color(if selected {
                tokens.accent
            } else {
                tokens.border
            })
            .bg(if selected {
                tokens.accent_rgb.with_alpha(0.1)
            } else {
                tokens.bg_input
            })
            .cursor_pointer()
            .hover(|style| {
                style
                    .border_color(tokens.accent)
                    .bg(tokens.accent_rgb.with_alpha(0.1))
            })
            .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                select(Some(value_for_click.clone()), window, cx);
                toggle(window, cx);
            })
            .child(
                img(format!("images/instances/{file}"))
                    .object_fit(ObjectFit::Contain)
                    .size(px(32.0)),
            )
            .into_any_element()
    });

    let upload = handlers.on_upload_icon.clone();
    let upload_toggle = handlers.on_toggle_icon_picker.clone();
    let remove = handlers.on_select_icon.clone();
    let remove_toggle = handlers.on_toggle_icon_picker.clone();

    let mut picker = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .w(px(248.0))
        .p(px(14.0))
        .rounded(tokens.radius_lg)
        .border_1()
        .border_color(tokens.border)
        .bg(tokens.bg_card)
        .shadow(vec![tokens.shadow_lg.to_box_shadow()])
        .child(
            div()
                .text_size(px(10.5))
                .font(tokens.font(gpui::FontWeight(600.0)))
                .text_color(tokens.text_secondary)
                .child("Logo de la Instancia"),
        )
        .child(div().grid().grid_cols(4).gap(px(6.0)).children(logos))
        .child(
            div()
                .flex()
                .gap(px(6.0))
                .pt(px(12.0))
                .border_t_1()
                .border_color(tokens.border)
                .child(
                    div()
                        .id("create-icon-upload")
                        .flex()
                        .flex_1()
                        .items_center()
                        .justify_center()
                        .gap(px(8.0))
                        .min_h(px(32.0))
                        .px(px(10.0))
                        .py(px(6.0))
                        .rounded(tokens.radius_sm)
                        .border_1()
                        .border_color(tokens.border)
                        .bg(tokens.bg_item_active)
                        .text_size(px(10.5))
                        .text_color(tokens.text_primary)
                        .cursor_pointer()
                        .hover(|style| style.border_color(tokens.accent))
                        .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                            cx.stop_propagation();
                            upload(window, cx);
                            upload_toggle(window, cx);
                        })
                        .child(icon("icons/ui/upload.svg", 14.0, tokens.text_primary))
                        .child("Subir logo"),
                ),
        );

    if state.icon.is_some() {
        picker = picker.child(
            div()
                .id("create-icon-remove")
                .flex()
                .items_center()
                .justify_center()
                .min_h(px(32.0))
                .px(px(10.0))
                .py(px(6.0))
                .rounded(tokens.radius_sm)
                .border_1()
                .border_color(tokens.border)
                .bg(tokens.bg_item_active)
                .cursor_pointer()
                .hover(|style| style.border_color(tokens.accent))
                .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                    cx.stop_propagation();
                    remove(None, window, cx);
                    remove_toggle(window, cx);
                })
                .child(icon("icons/ui/trash.svg", 14.0, tokens.text_primary)),
        );
    }

    picker.into_any_element()
}

fn render_manual(
    tokens: &Tokens,
    state: &CreateInstanceState,
    handlers: &CreateInstanceHandlers,
) -> AnyElement {
    let preview = state
        .icon
        .or(state.custom_icon)
        .map(asset_src)
        .unwrap_or_else(|| "icons/brand/cubic.svg".to_string());
    let toggle = handlers.on_toggle_icon_picker.clone();
    let disabled = state.busy;

    let trigger = div()
        .id("create-icon-trigger")
        .flex()
        .items_center()
        .justify_center()
        .size(px(88.0))
        .p(px(12.0))
        .flex_shrink_0()
        .rounded(tokens.radius_lg)
        .border_1()
        .border_color(if state.icon_picker_open {
            tokens.accent
        } else {
            tokens.border
        })
        .bg(if state.icon_picker_open {
            tokens.bg_item_active
        } else {
            tokens.bg_input
        })
        .when(disabled, |this| {
            this.opacity(tokens.disabled_opacity).cursor_not_allowed()
        })
        .when(!disabled, |this| {
            this.cursor_pointer()
                .hover(|style| style.border_color(tokens.accent).bg(tokens.bg_item_active))
                .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                    cx.stop_propagation();
                    toggle(window, cx);
                })
        })
        .child(img(preview).object_fit(ObjectFit::Contain).size(px(64.0)));

    let create_available = !disabled && !state.version_loading && state.can_create;
    let enter_create = handlers.on_create.clone();
    let name_wrap = div()
        .flex()
        .flex_col()
        .min_w(px(0.0))
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == "enter" && create_available {
                cx.stop_propagation();
                enter_create(window, cx);
            }
        })
        .child(state.name.clone());

    let mut input_group = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .child(field_label(
            tokens,
            i18n::t("createInstance.nameLabel").to_uppercase(),
        ))
        .child(name_wrap);
    if let Some(message) = state.name_error {
        input_group = input_group.child(
            div()
                .mt(px(4.0))
                .text_size(px(9.8))
                .text_color(tokens.error)
                .child(message.to_string()),
        );
    }

    let identity_row = div()
        .flex()
        .items_center()
        .gap(px(16.0))
        .w_full()
        .child(trigger)
        .child(input_group);

    let loader_buttons = LOADERS
        .into_iter()
        .enumerate()
        .map(|(index, (id, label, logo))| {
            let selected = state.loader == id;
            let handler = handlers.on_select_loader.clone();
            let id_owned = id.to_string();
            let is_first = index == 0;
            let is_last = index + 1 == LOADERS.len();
            let button = div()
                .id(("create-loader", index))
                .flex()
                .flex_1()
                .min_w(px(0.0))
                .items_center()
                .justify_center()
                .gap(px(8.0))
                .px(px(8.0))
                .py(px(12.0))
                .when(!is_first, |this| this.ml(px(-1.0)))
                .when(is_first, |this| {
                    this.rounded_tl(tokens.radius_sm)
                        .rounded_bl(tokens.radius_sm)
                })
                .when(is_last, |this| {
                    this.rounded_tr(tokens.radius_sm)
                        .rounded_br(tokens.radius_sm)
                })
                .border_1()
                .border_color(if selected {
                    tokens.accent
                } else {
                    tokens.border
                })
                .bg(if selected {
                    tokens.accent_rgb.with_alpha(0.1)
                } else {
                    tokens.accent_rgb.with_alpha(0.03)
                })
                .text_size(px(11.2))
                .font(tokens.font(gpui::FontWeight(600.0)))
                .text_color(if selected {
                    tokens.text_primary
                } else {
                    tokens.text_secondary
                })
                .when(disabled, |this| {
                    this.opacity(tokens.disabled_opacity).cursor_not_allowed()
                })
                .when(!disabled, |this| {
                    this.cursor_pointer()
                        .hover(move |style| {
                            if selected {
                                style
                            } else {
                                style
                                    .bg(tokens.accent_rgb.with_alpha(0.06))
                                    .text_color(tokens.text_primary)
                            }
                        })
                        .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                            cx.stop_propagation();
                            handler(id_owned.clone(), window, cx);
                        })
                })
                .child(
                    img(logo)
                        .object_fit(ObjectFit::Contain)
                        .size(px(20.0))
                        .flex_shrink_0(),
                )
                .child(
                    div()
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(label),
                );
            button.into_any_element()
        });

    let filter_segments = [
        (
            false,
            i18n::t("createInstance.allVersionsLabel"),
            "create-filter-all",
        ),
        (
            true,
            i18n::t("createInstance.installedLabel"),
            "create-filter-installed",
        ),
    ];
    let segment_buttons =
        filter_segments
            .into_iter()
            .enumerate()
            .map(|(index, (value, label, id))| {
                let active = state.only_installed == value;
                let handler = handlers.on_toggle_only_installed.clone();
                let is_first = index == 0;
                div()
                    .id(id)
                    .flex()
                    .items_center()
                    .justify_center()
                    .px(px(10.0))
                    .py(px(6.0))
                    .when(!is_first, |this| this.ml(px(-1.0)))
                    .when(is_first, |this| {
                        this.rounded_tl(tokens.radius_sm)
                            .rounded_bl(tokens.radius_sm)
                    })
                    .when(!is_first, |this| {
                        this.rounded_tr(tokens.radius_sm)
                            .rounded_br(tokens.radius_sm)
                    })
                    .border_1()
                    .border_color(if active { tokens.accent } else { tokens.border })
                    .bg(if active {
                        tokens.accent_rgb.with_alpha(0.1)
                    } else {
                        tokens.accent_rgb.with_alpha(0.03)
                    })
                    .text_size(px(11.2))
                    .font(tokens.font(gpui::FontWeight(600.0)))
                    .text_color(if active {
                        tokens.text_primary
                    } else {
                        tokens.text_secondary
                    })
                    .when(disabled, |this| {
                        this.opacity(tokens.disabled_opacity).cursor_not_allowed()
                    })
                    .when(!disabled, |this| {
                        this.cursor_pointer()
                            .hover(move |style| {
                                if active {
                                    style
                                } else {
                                    style
                                        .bg(tokens.accent_rgb.with_alpha(0.06))
                                        .text_color(tokens.text_primary)
                                }
                            })
                            .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                                cx.stop_propagation();
                                handler(value, window, cx);
                            })
                    })
                    .child(label)
                    .into_any_element()
            });
    let only_installed_row = div()
        .flex()
        .items_center()
        .justify_between()
        .w_full()
        .child(
            div()
                .text_size(px(11.2))
                .font(tokens.font(gpui::FontWeight(600.0)))
                .text_color(tokens.text_secondary)
                .child(i18n::t("createInstance.filterVersionsLabel")),
        )
        .child(div().flex().children(segment_buttons));

    let version_selector = div()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .w_full()
        .min_w(px(0.0))
        .child(div().flex().w_full().children(loader_buttons))
        .child(only_installed_row)
        .child(
            div()
                .flex()
                .w_full()
                .child(div().flex_1().min_w(px(0.0)).child(state.mc_select.clone()))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .child(state.loader_select.clone()),
                ),
        );

    let mut layout = div()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .w_full()
        .child(identity_row);
    if state.icon_picker_open && !disabled {
        layout = layout.child(render_icon_picker(tokens, state, handlers));
    }
    layout.child(version_selector).into_any_element()
}

fn render_manual_footer(
    tokens: &Tokens,
    state: &CreateInstanceState,
    handlers: &CreateInstanceHandlers,
) -> AnyElement {
    let close = handlers.on_close.clone();
    let create = handlers.on_create.clone();
    let cancel_disabled = state.busy;
    let create_disabled = state.busy || state.version_loading || !state.can_create;

    let cancel = secondary_button(tokens, "create-cancel", cancel_disabled)
        .child("Cancelar")
        .when(!cancel_disabled, move |this| {
            this.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                close(window, cx);
            })
        });

    let create_btn = primary_button(tokens, "create-submit", create_disabled)
        .when(state.busy, |this| {
            this.child(spinner(tokens.accent_text, 16.0, "create-footer-spinner"))
        })
        .when(!state.busy, |this| {
            this.child(icon("icons/nav/create.svg", 16.0, tokens.accent_text))
        })
        .child(if state.busy {
            "Creando..."
        } else {
            "Crear Instancia"
        })
        .when(!create_disabled, move |this| {
            this.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                create(window, cx);
            })
        });

    div()
        .flex()
        .items_center()
        .justify_end()
        .w_full()
        .gap(px(10.0))
        .child(cancel)
        .child(create_btn)
        .into_any_element()
}

fn render_tab_bar(
    tokens: &Tokens,
    state: &CreateInstanceState,
    handlers: &CreateInstanceHandlers,
) -> AnyElement {
    let tabs = [
        ("modrinth", "Modrinth"),
        ("curseforge", "CurseForge"),
        ("local", "Local"),
    ];
    let disabled = state.busy;
    let buttons = tabs.into_iter().map(|(id, label)| {
        let active = state.tab == id;
        let handler = handlers.on_tab.clone();
        let id_owned = id.to_string();
        let logo: AnyElement = match id {
            "modrinth" => img("images/instances/modth.png")
                .object_fit(ObjectFit::Contain)
                .size(px(18.0))
                .into_any_element(),
            "curseforge" => img("images/instances/curseforge.png")
                .object_fit(ObjectFit::Contain)
                .size(px(18.0))
                .into_any_element(),
            _ => icon(
                "icons/instance/folder.svg",
                18.0,
                if active {
                    tokens.text_primary
                } else {
                    tokens.text_secondary
                },
            ),
        };
        div()
            .id(SharedString::from(format!("create-pack-tab-{id}")))
            .flex()
            .flex_1()
            .min_w(px(0.0))
            .items_center()
            .justify_center()
            .gap(px(6.0))
            .p(px(8.0))
            .rounded(tokens.radius_sm)
            .border_1()
            .border_color(if active {
                tokens.accent
            } else {
                gpui::hsla(0.0, 0.0, 0.0, 0.0)
            })
            .when(active, |this| this.bg(tokens.accent_rgb.with_alpha(0.1)))
            .text_size(px(10.92))
            .font(tokens.font(gpui::FontWeight(600.0)))
            .text_color(if active {
                tokens.text_primary
            } else {
                tokens.text_secondary
            })
            .when(disabled, |this| {
                this.opacity(tokens.disabled_opacity).cursor_not_allowed()
            })
            .when(!disabled, |this| {
                this.cursor_pointer()
                    .hover(|style| {
                        style
                            .bg(tokens.bg_item_active)
                            .text_color(tokens.text_primary)
                    })
                    .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                        cx.stop_propagation();
                        handler(id_owned.clone(), window, cx);
                    })
            })
            .child(logo)
            .child(label)
            .into_any_element()
    });

    div()
        .flex()
        .gap(px(4.0))
        .p(px(4.0))
        .w_full()
        .rounded(tokens.radius_lg)
        .border_1()
        .border_color(tokens.border)
        .bg(tokens.bg_input)
        .children(buttons)
        .into_any_element()
}

fn pack_info_row(
    tokens: &Tokens,
    label: impl Into<SharedString>,
    value: String,
    summary: bool,
) -> AnyElement {
    let label: SharedString = label.into();
    div()
        .flex()
        .items_baseline()
        .gap(px(8.0))
        .w_full()
        .child(
            div()
                .w(px(80.0))
                .flex_shrink_0()
                .text_size(px(9.8))
                .font(tokens.font(gpui::FontWeight(600.0)))
                .text_color(tokens.text_secondary)
                .child(label),
        )
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .text_size(if summary { px(11.2) } else { px(11.9) })
                .text_color(if summary {
                    tokens.text_secondary
                } else {
                    tokens.text_primary
                })
                .whitespace_normal()
                .child(value),
        )
        .into_any_element()
}

fn render_pack_info(
    tokens: &Tokens,
    info: &LocalPackInfo,
    on_change_file: AnyElement,
) -> AnyElement {
    let mut header_info = div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .flex_1()
        .min_w(px(0.0))
        .child(pack_info_row(tokens, "Pack", info.name.clone(), false))
        .child(pack_info_row(
            tokens,
            "Versión",
            info.version.clone(),
            false,
        ));
    if let Some(author) = info.author.as_ref() {
        header_info = header_info.child(pack_info_row(tokens, "Autor", author.clone(), false));
    }
    if let Some(summary) = info.summary.as_ref() {
        header_info =
            header_info.child(pack_info_row(tokens, "Descripción", summary.clone(), true));
    }
    header_info = header_info
        .child(pack_info_row(
            tokens,
            "Minecraft",
            info.minecraft_version
                .clone()
                .unwrap_or_else(|| "—".to_string()),
            false,
        ))
        .child(pack_info_row(
            tokens,
            i18n::t("instanceView.details.loader"),
            {
                let loader = info.loader.clone().unwrap_or_else(|| "Vanilla".to_string());
                match info.loader_version.as_ref() {
                    Some(version) => format!("{loader} {version}"),
                    None => loader,
                }
            },
            false,
        ))
        .child(pack_info_row(
            tokens,
            "Formato",
            if info.format.eq_ignore_ascii_case("curseforge") {
                "CurseForge".to_string()
            } else {
                "Modrinth".to_string()
            },
            false,
        ))
        .child(pack_info_row(
            tokens,
            "Archivos",
            format!("{} mods/archivos", info.file_count),
            false,
        ));

    let mut header = div().flex().items_start().gap(px(12.0)).w_full();
    if let Some(icon_path) = info.icon.as_ref() {
        header = header.child(
            img(icon_path.clone())
                .object_fit(ObjectFit::Cover)
                .size(px(56.0))
                .flex_shrink_0()
                .rounded(tokens.radius_sm)
                .bg(tokens.bg_card),
        );
    }
    header = header.child(header_info);

    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .w_full()
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .p(px(12.0))
                .w_full()
                .rounded(tokens.radius_sm)
                .border_1()
                .border_color(tokens.border)
                .bg(tokens.accent_rgb.with_alpha(0.02))
                .child(header),
        )
        .child(on_change_file)
        .into_any_element()
}

fn render_local_tab(
    tokens: &Tokens,
    state: &CreateInstanceState,
    handlers: &CreateInstanceHandlers,
) -> AnyElement {
    if state.local_pack_parsing {
        return div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .w_full()
            .min_h(px(220.0))
            .text_size(px(12.6))
            .text_color(tokens.text_secondary)
            .child("Analizando modpack...")
            .into_any_element();
    }

    if let Some(info) = state.local_pack_info {
        let confirm = handlers.on_mrpack_confirm.clone();
        let can_import = !state.busy && state.local_pack_name_valid;
        let enter_confirm = handlers.on_mrpack_confirm.clone();
        let name_wrap = div()
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "enter" && can_import {
                    cx.stop_propagation();
                    enter_confirm(window, cx);
                }
            })
            .child(state.local_pack_name.clone());

        let change_file_handler = handlers.on_import_mrpack.clone();
        let change_file = div()
            .id("local-pack-change-file")
            .flex()
            .items_center()
            .justify_center()
            .px(px(12.0))
            .py(px(6.0))
            .rounded(tokens.radius_sm)
            .border_1()
            .border_color(tokens.border)
            .bg(gpui::hsla(0.0, 0.0, 0.0, 0.0))
            .text_size(px(10.5))
            .text_color(tokens.text_secondary)
            .cursor_pointer()
            .hover(|style| {
                style
                    .border_color(tokens.text_secondary)
                    .text_color(tokens.text_primary)
            })
            .when(state.busy, |this| {
                this.opacity(tokens.disabled_opacity).cursor_not_allowed()
            })
            .when(!state.busy, move |this| {
                this.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                    cx.stop_propagation();
                    change_file_handler(window, cx);
                })
            })
            .child("Cambiar archivo")
            .into_any_element();

        let import_button = primary_button(tokens, "local-pack-import", !can_import)
            .when(state.busy, |this| {
                this.child(spinner(tokens.accent_text, 16.0, "local-pack-spinner"))
            })
            .when(!state.busy, |this| {
                this.child(icon("icons/ui/download.svg", 16.0, tokens.accent_text))
            })
            .child(if state.busy {
                "Importando..."
            } else {
                "Importar Modpack"
            })
            .when(can_import, move |this| {
                this.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                    cx.stop_propagation();
                    confirm(window, cx);
                })
            });

        return div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .w_full()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .w_full()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w(px(0.0))
                            .mt(px(4.0))
                            .child(field_label(
                                tokens,
                                i18n::t("createInstance.nameLabel").to_uppercase(),
                            ))
                            .child(name_wrap),
                    )
                    .when_some(state.local_pack_path, |this, path| {
                        this.child(
                            div()
                                .w_full()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_size(px(10.0))
                                .text_color(tokens.text_muted)
                                .child(path.to_string()),
                        )
                    })
                    .child(render_pack_info(tokens, info, change_file)),
            )
            .child(div().flex().justify_end().w_full().child(import_button))
            .into_any_element();
    }

    if state.instance_import_loading || state.instance_import.is_some() {
        return render_instance_import(tokens, state, handlers);
    }

    let import_mrpack = handlers.on_import_mrpack.clone();
    let import_instance = handlers.on_import_instance.clone();
    let disabled = state.busy || state.local_pack_parsing;

    let modpack_zone = div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(12.0))
        .p(px(20.0))
        .w_full()
        .rounded(tokens.radius_lg)
        .border_1()
        .border_color(tokens.border)
        .bg(tokens.bg_card)
        .child(icon(
            "icons/instance/puzzle.svg",
            24.0,
            tokens.text_secondary,
        ))
        .child(
            div()
                .text_size(px(12.6))
                .font(tokens.font(gpui::FontWeight(600.0)))
                .text_color(tokens.text_primary)
                .child("Modpack"),
        )
        .child(
            div()
                .text_size(px(10.92))
                .text_color(tokens.text_secondary)
                .text_center()
                .child("Seleccionar archivo"),
        )
        .child(
            primary_button(tokens, "local-choose-mrpack", disabled)
                .child("Seleccionar archivo .mrpack o .zip")
                .when(!disabled, move |this| {
                    this.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                        cx.stop_propagation();
                        import_mrpack(window, cx);
                    })
                }),
        );

    let instance_zone = div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(12.0))
        .p(px(20.0))
        .w_full()
        .rounded(tokens.radius_lg)
        .border_1()
        .border_color(tokens.border)
        .bg(tokens.bg_card)
        .child(icon(
            "icons/instance/folder.svg",
            24.0,
            tokens.text_secondary,
        ))
        .child(
            div()
                .text_size(px(12.6))
                .font(tokens.font(gpui::FontWeight(600.0)))
                .text_color(tokens.text_primary)
                .child("Importar instancia"),
        )
        .child(
            div()
                .text_size(px(10.92))
                .text_color(tokens.text_secondary)
                .text_center()
                .child("Desde un archivo .zip"),
        )
        .child(
            secondary_button(tokens, "local-choose-zip", state.busy)
                .child("Seleccionar .zip")
                .when(!state.busy, move |this| {
                    this.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                        cx.stop_propagation();
                        import_instance(window, cx);
                    })
                }),
        );

    div()
        .grid()
        .grid_cols(2)
        .gap(px(12.0))
        .w_full()
        .min_h(px(220.0))
        .child(modpack_zone)
        .child(instance_zone)
        .into_any_element()
}

fn render_instance_import(
    tokens: &Tokens,
    state: &CreateInstanceState,
    handlers: &CreateInstanceHandlers,
) -> AnyElement {
    if state.instance_import_loading {
        return div()
            .flex()
            .items_center()
            .justify_center()
            .w_full()
            .min_h(px(250.0))
            .gap(px(10.0))
            .text_size(px(12.6))
            .text_color(tokens.text_secondary)
            .child(spinner(
                tokens.text_secondary,
                16.0,
                "instance-detect-spinner",
            ))
            .child("Analizando...")
            .into_any_element();
    }

    let select_handler = handlers.on_import_instance.clone();
    let select_disabled = state.busy || state.instance_import_loading;

    let Some(data) = state.instance_import else {
        return div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(16.0))
            .flex_1()
            .w_full()
            .min_h(px(250.0))
            .child(
                div()
                    .text_size(px(11.9))
                    .text_color(tokens.text_secondary)
                    .text_center()
                    .child("Selecciona un archivo .zip exportado desde MultiMC, Prism Launcher, PineconeMC, Freesm Launcher u otro launcher compatible."),
            )
            .child(
                primary_button(tokens, "instance-select-zip", select_disabled)
                    .child("Seleccionar .zip")
                    .when(!select_disabled, move |this| {
                        this.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                            cx.stop_propagation();
                            select_handler(window, cx);
                        })
                    }),
            )
            .into_any_element();
    };

    let change_handler = handlers.on_import_instance.clone();
    let change_file = secondary_button(tokens, "instance-change-file", state.busy)
        .child("Cambiar archivo")
        .when(!state.busy, move |this| {
            this.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                change_handler(window, cx);
            })
        });

    let can_import = !state.busy && state.instance_name_valid;
    let enter_confirm = handlers.on_instance_confirm.clone();
    let name_wrap = div()
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == "enter" && can_import {
                cx.stop_propagation();
                enter_confirm(window, cx);
            }
        })
        .child(state.instance_name.clone());

    let mc_version = data
        .minecraft_version
        .clone()
        .unwrap_or_else(|| "—".to_string());
    let loader = {
        let base = data.loader.clone().unwrap_or_else(|| "Vanilla".to_string());
        match data.loader_version.as_ref() {
            Some(version) => format!("{base} {version}"),
            None => base,
        }
    };
    let info_row = |label: &'static str, value: String| {
        div()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(
                div()
                    .text_size(px(9.1))
                    .font(tokens.font(gpui::FontWeight(600.0)))
                    .text_color(tokens.text_secondary)
                    .child(label),
            )
            .child(
                div()
                    .text_size(px(11.9))
                    .text_color(tokens.text_primary)
                    .child(value),
            )
            .into_any_element()
    };

    let warnings = div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .children(data.warnings.iter().map(|warning| {
            div()
                .p(px(8.0))
                .px(px(12.0))
                .rounded(tokens.radius_sm)
                .border_1()
                .border_color(tokens.warning_rgb.with_alpha(0.2))
                .bg(tokens.warning_rgb.with_alpha(0.1))
                .text_size(px(10.5))
                .text_color(tokens.warning)
                .child(warning.clone())
                .into_any_element()
        }));

    let cancel_handler = handlers.on_instance_cancel.clone();
    let confirm_handler = handlers.on_instance_confirm.clone();

    div()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .w_full()
        .min_h(px(250.0))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(14.0))
                .flex_1()
                .w_full()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(12.0))
                        .w_full()
                        .p(px(10.0))
                        .px(px(12.0))
                        .rounded(tokens.radius_sm)
                        .border_1()
                        .border_color(tokens.border)
                        .bg(tokens.accent_rgb.with_alpha(0.02))
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_size(px(11.2))
                                .text_color(tokens.text_primary)
                                .child(data.file_path.clone().unwrap_or_default()),
                        )
                        .child(change_file),
                )
                .child(
                    div()
                        .flex()
                        .self_start()
                        .px(px(12.0))
                        .py(px(6.0))
                        .rounded(tokens.radius_sm)
                        .bg(tokens.accent_rgb.with_alpha(0.08))
                        .text_size(px(10.5))
                        .font(tokens.font(gpui::FontWeight(600.0)))
                        .text_color(tokens.text_secondary)
                        .child(format!("Formato detectado: {}", data.format_name)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(5.0))
                        .child(field_label(
                            tokens,
                            i18n::t("createInstance.nameLabel").to_uppercase(),
                        ))
                        .child(name_wrap),
                )
                .child(
                    div()
                        .grid()
                        .grid_cols(2)
                        .gap(px(10.0))
                        .w_full()
                        .p(px(10.0))
                        .px(px(12.0))
                        .rounded(tokens.radius_sm)
                        .border_1()
                        .border_color(tokens.border)
                        .bg(tokens.bg_card)
                        .child(info_row("Versión de Minecraft", mc_version))
                        .child(info_row("Versión", loader)),
                )
                .when(!data.warnings.is_empty(), |this| this.child(warnings)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_end()
                .gap(px(10.0))
                .w_full()
                .child(
                    secondary_button(tokens, "instance-import-cancel", state.busy)
                        .child("Cancelar")
                        .when(!state.busy, move |this| {
                            this.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                                cx.stop_propagation();
                                cancel_handler(window, cx);
                            })
                        }),
                )
                .child(
                    primary_button(tokens, "instance-import-confirm", !can_import)
                        .when(state.busy, |this| {
                            this.child(spinner(tokens.accent_text, 16.0, "instance-import-spinner"))
                        })
                        .child(if state.busy {
                            "Importando..."
                        } else {
                            "Importar instancia"
                        })
                        .when(can_import, move |this| {
                            this.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                                cx.stop_propagation();
                                confirm_handler(window, cx);
                            })
                        }),
                ),
        )
        .into_any_element()
}

fn migration_phase_label(phase: &str) -> &'static str {
    match phase {
        "preparing" => "Preparando archivos…",
        "copying" => "Copiando datos…",
        "installing" => "Guardando instancia…",
        "cancelling" => "Cancelando y limpiando…",
        _ => "",
    }
}

fn migration_result_label(status: &str) -> &'static str {
    match status {
        "success" => "Migrada",
        "error" => "No se pudo migrar",
        "cancelled" => "Cancelada",
        _ => "",
    }
}

fn migration_version_label(row: &MigrationRow) -> String {
    let Some(mc_version) = row.mc_version.as_ref() else {
        return "—".to_string();
    };
    let Some(loader) = row.loader.as_ref() else {
        return mc_version.clone();
    };
    match row.loader_version.as_ref() {
        Some(version) => format!("{mc_version} · {loader} {version}"),
        None => format!("{mc_version} · {loader}"),
    }
}

fn render_migration(
    tokens: &Tokens,
    state: &CreateInstanceState,
    handlers: &CreateInstanceHandlers,
) -> AnyElement {
    const PROVIDERS: [(&str, &str, &str, &str); 4] = [
        (
            "official",
            "Launcher oficial",
            "Perfiles de Minecraft: Java Edition",
            "Selecciona la carpeta .minecraft que contiene launcher_profiles.json.",
        ),
        (
            "multimc",
            "MultiMC (Forks)",
            "MultiMC · PolyMC · Prism Launcher · Freesm Launcher",
            "Selecciona la carpeta del launcher, su carpeta instances o una instancia individual.",
        ),
        (
            "xmcl",
            "X Minecraft Launcher",
            "Instancias de x-minecraft-launcher (XMCL)",
            "Selecciona la carpeta de datos de XMCL (la que contiene instances.json o instances).",
        ),
        (
            "sklauncher",
            "SKLauncher",
            "Instancias de SKLauncher 4",
            "Selecciona la carpeta de datos de SKLauncher (la que contiene instances.json).",
        ),
    ];

    let busy = state.migration_scanning || state.migration_importing;
    let active_provider = if PROVIDERS
        .iter()
        .any(|(id, _, _, _)| *id == state.migration_provider)
    {
        state.migration_provider
    } else {
        "official"
    };
    let folder_hint = PROVIDERS
        .iter()
        .find(|(id, _, _, _)| *id == active_provider)
        .map(|(_, _, _, folder)| *folder)
        .unwrap_or("");

    let providers = PROVIDERS.into_iter().map(|(id, label, hint, _)| {
        let active = state.migration_provider == id
            || (state.migration_provider.is_empty() && id == "official");
        let handler = handlers.on_migrate_provider.clone();
        let id_owned = id.to_string();
        let icon_el = if id == "official" {
            img("images/instances/vanilla.png")
                .object_fit(ObjectFit::Contain)
                .size(px(22.0))
                .into_any_element()
        } else {
            icon("icons/instance/folder.svg", 22.0, tokens.text_secondary)
        };
        div()
            .id(SharedString::from(format!("migration-provider-{id}")))
            .flex()
            .items_center()
            .gap(px(12.0))
            .p(px(14.0))
            .w_full()
            .min_w(px(0.0))
            .rounded(tokens.radius)
            .border_1()
            .border_color(if active { tokens.accent } else { tokens.border })
            .bg(if active {
                tokens.bg_item_active
            } else {
                tokens.bg_input
            })
            .text_color(tokens.text_primary)
            .when(busy, |this| {
                this.opacity(tokens.disabled_opacity).cursor_not_allowed()
            })
            .when(!busy, |this| {
                this.cursor_pointer()
                    .hover(|style| style.border_color(tokens.accent))
                    .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                        cx.stop_propagation();
                        handler(id_owned.clone(), window, cx);
                    })
            })
            .child(icon_el)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .min_w(px(0.0))
                    .child(
                        div()
                            .text_size(tokens.font_size_sm)
                            .font(tokens.font(tokens.font_weight_medium))
                            .text_color(tokens.text_primary)
                            .child(label),
                    )
                    .child(
                        div()
                            .text_size(tokens.font_size_label)
                            .text_color(tokens.text_secondary)
                            .whitespace_normal()
                            .child(hint),
                    ),
            )
            .into_any_element()
    });

    let detect_handler = handlers.on_migrate_detect.clone();
    let browse_handler = handlers.on_migrate_browse.clone();
    let detect_button = primary_button(tokens, "migration-detect", busy)
        .when(state.migration_scanning, |this| {
            this.child(spinner(tokens.accent_text, 16.0, "migration-scan-spinner"))
        })
        .child(if state.migration_scanning {
            "Buscando instancias…"
        } else {
            "Buscar instalaciones"
        })
        .when(!busy, move |this| {
            this.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                detect_handler(window, cx);
            })
        });
    let browse_button = secondary_button(tokens, "migration-browse", busy)
        .child("Elegir carpeta")
        .when(!busy, move |this| {
            this.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                browse_handler(window, cx);
            })
        });

    let mut section = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .w_full()
        .min_w(px(0.0))
        .child(
            div()
                .text_size(tokens.font_size_sm)
                .line_height(px(18.0))
                .text_color(tokens.text_secondary)
                .whitespace_normal()
                .child("Trae tus instancias a CubicLauncher: mundos, mods, configuraciones y packs. Se copiarán los datos conservando los originales. Inicia sesión en tus cuentas desde CubicLauncher."),
        )
        .child(
            div()
                .grid()
                .grid_cols(2)
                .gap(px(10.0))
                .w_full()
                .children(providers),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.0))
                .child(detect_button)
                .child(browse_button),
        )
        .child(
            div()
                .text_size(tokens.font_size_sm)
                .line_height(px(18.0))
                .text_color(tokens.text_secondary)
                .child(folder_hint),
        );

    if let Some(location) = state.migration_location {
        section = section.child(
            div()
                .text_size(tokens.font_size_label)
                .text_color(tokens.text_muted)
                .whitespace_normal()
                .child(location.to_string()),
        );
    }

    if let Some(error) = state.error {
        section = section.child(
            div()
                .text_size(tokens.font_size_sm)
                .text_color(tokens.error)
                .whitespace_normal()
                .child(error.to_string()),
        );
    }

    let issues = state.migration_issues.iter().map(|issue| {
        div()
            .text_size(tokens.font_size_sm)
            .text_color(tokens.error)
            .whitespace_normal()
            .child(issue.clone())
            .into_any_element()
    });
    section = section.children(issues);

    let selected_count = state
        .migration_rows
        .iter()
        .filter(|row| row.selected)
        .count();
    let total_count = state.migration_rows.len();

    if !state.migration_results.is_empty() {
        let success_count = state
            .migration_results
            .iter()
            .filter(|result| result.status == "success")
            .count();
        let result_rows = state.migration_results.iter().map(|result| {
            let mut row = div()
                .flex()
                .flex_wrap()
                .justify_between()
                .gap(px(6.0))
                .p(px(10.0))
                .w_full()
                .rounded(tokens.radius_sm)
                .border_1()
                .border_color(if result.status == "error" {
                    tokens.error
                } else {
                    tokens.border
                })
                .text_size(tokens.font_size_sm)
                .child(
                    div()
                        .font(tokens.font(tokens.font_weight_medium))
                        .text_color(tokens.text_primary)
                        .child(result.name.clone()),
                )
                .child(
                    div()
                        .text_color(tokens.text_secondary)
                        .child(migration_result_label(&result.status)),
                );
            if let Some(error) = result.error.as_ref()
                && result.status != "cancelled"
            {
                row = row.child(
                    div()
                        .w_full()
                        .text_size(tokens.font_size_label)
                        .text_color(tokens.text_secondary)
                        .child(error.clone()),
                );
            }
            row.into_any_element()
        });
        let done = handlers.on_migrate_done.clone();
        section = section.child(
            div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .w_full()
                .text_size(tokens.font_size_sm)
                .child(
                    div()
                        .text_size(tokens.font_size_control)
                        .font(tokens.font(tokens.font_weight_bold))
                        .text_color(tokens.text_primary)
                        .child(format!(
                            "{success_count} de {} instancias migradas",
                            state.migration_results.len()
                        )),
                )
                .children(result_rows)
                .child(
                    div()
                        .text_size(tokens.font_size_sm)
                        .line_height(px(18.0))
                        .text_color(tokens.text_secondary)
                        .child("Las versiones y loaders de las instancias migradas se añaden a la cola de descargas. Puedes revisar su instalación allí."),
                )
                .child(
                    primary_button(tokens, "migration-done", false)
                        .child("Listo")
                        .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                            cx.stop_propagation();
                            done(window, cx);
                        }),
                ),
        );
    } else if total_count > 0 {
        let toggle_all = handlers.on_migrate_toggle_all.clone();
        let toolbar = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .w_full()
            .text_size(tokens.font_size_sm)
            .text_color(tokens.text_secondary)
            .child(format!(
                "{selected_count} de {total_count} instancias seleccionadas"
            ))
            .child(
                secondary_button(
                    tokens,
                    "migration-toggle-all",
                    busy || !state.migration_token_present,
                )
                .child("Seleccionar / desmarcar todas")
                .when(!busy && state.migration_token_present, move |this| {
                    this.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                        cx.stop_propagation();
                        toggle_all(window, cx);
                    })
                }),
            );

        let candidates = state.migration_rows.iter().map(|row| {
            let row_disabled = busy || !row.is_selectable() || !state.migration_token_present;
            let toggle = handlers.on_migrate_toggle.clone();
            let row_id = row.id.clone();
            let mut card = div()
                .flex()
                .flex_col()
                .gap(px(7.0))
                .p(px(12.0))
                .w_full()
                .min_w(px(0.0))
                .rounded(tokens.radius_sm)
                .border_1()
                .border_color(if row.selected {
                    tokens.accent_rgb.with_alpha(0.5)
                } else {
                    tokens.border
                })
                .bg(tokens.bg_input);

            let checkbox = div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(18.0))
                .flex_shrink_0()
                .rounded(tokens.radius_sm)
                .border_1()
                .border_color(if row.selected {
                    tokens.accent
                } else {
                    tokens.border
                })
                .bg(if row.selected {
                    tokens.accent
                } else {
                    tokens.bg_input
                })
                .when(row.selected, |this| {
                    this.child(
                        div()
                            .text_size(px(11.0))
                            .font(tokens.font(gpui::FontWeight::EXTRA_BOLD))
                            .text_color(tokens.accent_text)
                            .child("✓"),
                    )
                });

            let title_row = div()
                .id(SharedString::from(format!("migration-row-toggle-{}", row.id)))
                .flex()
                .items_center()
                .gap(px(8.0))
                .w_full()
                .text_size(tokens.font_size_sm)
                .text_color(tokens.text_primary)
                .when(!row_disabled, |this| {
                    this.cursor_pointer()
                        .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                            cx.stop_propagation();
                            toggle(row_id.clone(), window, cx);
                        })
                })
                .when(row_disabled, |this| this.opacity(tokens.disabled_opacity))
                .child(checkbox)
                .child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .font(tokens.font(tokens.font_weight_medium))
                        .whitespace_normal()
                        .child(row.name.clone()),
                );

            card = card
                .child(title_row)
                .child(
                    div()
                        .text_size(tokens.font_size_label)
                        .text_color(tokens.text_secondary)
                        .child(migration_version_label(row)),
                )
                .child(
                    div()
                        .text_size(tokens.font_size_label)
                        .text_color(tokens.text_muted)
                        .whitespace_normal()
                        .child(row.source.clone()),
                );

            if row.reinstalls_components {
                card = card.child(
                    div()
                        .p(px(6.0))
                        .px(px(8.0))
                        .rounded(tokens.radius_sm)
                        .bg(tokens.surface_hover)
                        .text_size(tokens.font_size_label)
                        .text_color(tokens.text_secondary)
                        .whitespace_normal()
                        .child("Se reinstalarán las versiones publicadas de los componentes detectados. Los ajustes locales de bibliotecas y argumentos de sus parches no se copiarán."),
                );
            }
            if row.shared_directory {
                card = card.child(
                    div()
                        .p(px(6.0))
                        .px(px(8.0))
                        .rounded(tokens.radius_sm)
                        .bg(tokens.surface_hover)
                        .text_size(tokens.font_size_label)
                        .text_color(tokens.text_secondary)
                        .whitespace_normal()
                        .child("Este perfil comparte la carpeta de juego con otros perfiles. Cada instancia seleccionada recibirá una copia de esos mismos datos."),
                );
            }
            if let Some(error) = row.error.as_ref() {
                card = card.child(
                    div()
                        .text_size(tokens.font_size_sm)
                        .text_color(tokens.error)
                        .whitespace_normal()
                        .child(error.clone()),
                );
            } else if row.selected {
                card = card.child(
                    div()
                        .text_size(tokens.font_size_label)
                        .text_color(tokens.text_secondary)
                        .child("Nombre en CubicLauncher"),
                );
                if let Some(input) = state.migration_name_inputs.get(&row.id) {
                    card = card.child(input.clone());
                }
            }
            card.into_any_element()
        });

        section = section.child(toolbar).child(
            div()
                .id("migration-candidates")
                .flex()
                .flex_col()
                .gap(px(8.0))
                .w_full()
                .max_h(px(240.0))
                .overflow_y_scroll()
                .p(px(2.0))
                .children(candidates),
        );

        if state.migration_importing {
            let cancel = handlers.on_migrate_cancel.clone();
            let mut progress_card = div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .w_full()
                .text_size(tokens.font_size_sm);
            if let Some(progress) = state.migration_progress {
                let phase = migration_phase_label(&progress.phase);
                let percent = progress.percent.min(100);
                let phase_line = if progress.phase == "copying" {
                    format!("{phase} {percent}%")
                } else {
                    phase.to_string()
                };
                let mut bar = div()
                    .w_full()
                    .h(px(7.0))
                    .rounded(tokens.radius_sm)
                    .bg(tokens.bg_input);
                if progress.phase == "copying" {
                    bar = bar.child(
                        div()
                            .h_full()
                            .w(relative(percent as f32 / 100.0))
                            .rounded(tokens.radius_sm)
                            .bg(tokens.accent),
                    );
                }
                progress_card = progress_card
                    .child(
                        div()
                            .font(tokens.font(tokens.font_weight_medium))
                            .text_color(tokens.text_primary)
                            .child(i18n::t_params(
                                "migration.progressDetail",
                                &[
                                    ("index", &progress.index.to_string()),
                                    ("total", &progress.count.to_string()),
                                    ("name", &progress.name),
                                ],
                            )),
                    )
                    .child(div().text_color(tokens.text_secondary).child(phase_line))
                    .child(bar);
                if let Some(file) = progress.file.as_ref() {
                    progress_card = progress_card.child(
                        div()
                            .text_size(tokens.font_size_label)
                            .text_color(tokens.text_muted)
                            .whitespace_normal()
                            .child(file.clone()),
                    );
                }
            }
            progress_card = progress_card.child(
                secondary_button(tokens, "migration-cancel", state.migration_cancelling)
                    .child(if state.migration_cancelling {
                        "Cancelando y limpiando…"
                    } else {
                        "Cancelar"
                    })
                    .when(!state.migration_cancelling, move |this| {
                        this.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                            cx.stop_propagation();
                            cancel(window, cx);
                        })
                    }),
            );
            section = section.child(progress_card);
        } else {
            let import = handlers.on_migrate_import.clone();
            let can_import = state.migration_can_import && !busy && selected_count > 0;
            if selected_count > 0 && !state.migration_names_valid {
                section = section.child(
                    div()
                        .text_size(tokens.font_size_sm)
                        .text_color(tokens.error)
                        .child(
                            "Usa nombres válidos y únicos, distintos de tus instancias existentes.",
                        ),
                );
            }
            section = section.child(
                primary_button(tokens, "migration-import", !can_import)
                    .child(format!("Migrar {selected_count} instancias"))
                    .when(can_import, move |this| {
                        this.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                            cx.stop_propagation();
                            import(window, cx);
                        })
                    }),
            );
        }
    } else if state.migration_scanned && !state.migration_scanning {
        section = section.child(
            div()
                .p(px(20.0))
                .w_full()
                .text_center()
                .text_size(tokens.font_size_sm)
                .text_color(tokens.text_secondary)
                .child("No se encontraron instancias. Prueba seleccionando la carpeta de tu launcher manualmente."),
        );
    }

    section.into_any_element()
}

fn render_pack(
    tokens: &Tokens,
    state: &CreateInstanceState,
    handlers: &CreateInstanceHandlers,
) -> AnyElement {
    let tab_bar = render_tab_bar(tokens, state, handlers);
    let step = match state.tab {
        "curseforge" => {
            let panel_state = crate::views::curseforge_panel::CurseForgePanelState {
                query: state.curseforge_query,
                version_select: state.curseforge_version_select,
                custom_name: state.modpack_custom_name,
                needs_custom_name: state.pack_needs_custom_name,
                custom_name_valid: state.pack_custom_name_valid,
                custom_name_error: state.pack_custom_name_error,
                results: state.curseforge_results,
                selected_project: state.curseforge_selected_project,
                versions: state.curseforge_versions,
                selected_version: state.curseforge_selected_version,
                loading: state.curseforge_loading,
                versions_loading: state.curseforge_versions_loading,
                busy: state.curseforge_busy,
                error: state.curseforge_error,
                description: state.curseforge_description,
                description_loading: state.curseforge_description_loading,
                description_images: state.curseforge_description_images,
            };
            let panel_handlers = crate::views::curseforge_panel::CurseForgePanelHandlers {
                on_search: handlers.on_curseforge_search.clone(),
                on_select_project: handlers.on_curseforge_select_project.clone(),
                on_select_version: handlers.on_curseforge_select_version.clone(),
                on_install: handlers.on_curseforge_install.clone(),
                on_confirm_custom_name: handlers.on_curseforge_confirm_custom_name.clone(),
                on_cancel_custom_name: handlers.on_curseforge_cancel_custom_name.clone(),
                on_back: handlers.on_curseforge_back.clone(),
            };
            crate::views::curseforge_panel::render(tokens, &panel_state, &panel_handlers)
        }
        "local" => render_local_tab(tokens, state, handlers),
        _ => {
            let panel_state = ModrinthPanelState {
                query: state.modrinth_query,
                version_select: state.modrinth_version_select,
                custom_name: state.modpack_custom_name,
                needs_custom_name: state.pack_needs_custom_name,
                custom_name_valid: state.pack_custom_name_valid,
                custom_name_error: state.pack_custom_name_error,
                readme: state.modrinth_readme,
                readme_loading: state.modrinth_readme_loading,
                readme_images: state.modrinth_readme_images,
                results: state.modrinth_results,
                selected_project: state.modrinth_selected_project,
                versions: state.modrinth_versions,
                selected_version: state.modrinth_selected_version,
                loading: state.modrinth_loading,
                versions_loading: state.modrinth_versions_loading,
                busy: state.modrinth_busy,
                error: state.modrinth_error,
            };
            let panel_handlers = ModrinthPanelHandlers {
                on_search: handlers.on_modrinth_search.clone(),
                on_select_project: handlers.on_modrinth_select_project.clone(),
                on_select_version: handlers.on_modrinth_select_version.clone(),
                on_install: handlers.on_modrinth_install.clone(),
                on_confirm_custom_name: handlers.on_modrinth_confirm_custom_name.clone(),
                on_cancel_custom_name: handlers.on_modrinth_cancel_custom_name.clone(),
                on_back: handlers.on_modrinth_back.clone(),
            };
            crate::views::modrinth_panel::render(tokens, &panel_state, &panel_handlers)
        }
    };

    let animated = animate_step("pack", state.tab, step, 0.0);
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .gap(px(16.0))
        .w_full()
        .child(tab_bar)
        .child(animated)
        .into_any_element()
}

pub fn render(
    tokens: &Tokens,
    state: &CreateInstanceState,
    handlers: &CreateInstanceHandlers,
    viewport: gpui::Size<gpui::Pixels>,
) -> AnyElement {
    let mode = state.mode;
    let tab = if state.tab.is_empty() {
        "manual"
    } else {
        state.tab
    };
    let busy = state.busy;

    let close_handler = handlers.on_close.clone();
    let close_click = handlers.on_close.clone();
    let close_key = handlers.on_close.clone();
    let close_disabled = busy;

    let close_button = div()
        .id("create-instance-close")
        .flex()
        .items_center()
        .justify_center()
        .p(tokens.space_xs)
        .rounded(tokens.radius_sm)
        .when(close_disabled, |this| {
            this.opacity(tokens.disabled_opacity).cursor_not_allowed()
        })
        .when(!close_disabled, |this| {
            this.cursor_pointer()
                .hover(|style| style.bg(tokens.surface_hover))
                .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                    cx.stop_propagation();
                    close_handler(window, cx);
                })
        })
        .child(icon("icons/ui/close.svg", 20.0, tokens.text_muted));

    let mut header_right = div().flex().items_center().gap(px(8.0)).ml_auto();
    if mode != "choose" {
        let change_mode = handlers.on_select_mode.clone();
        header_right = header_right.child(
            div()
                .id("create-change-method")
                .flex()
                .items_center()
                .gap(px(4.0))
                .px(px(8.0))
                .py(px(6.0))
                .rounded(tokens.radius_sm)
                .border_1()
                .border_color(gpui::hsla(0.0, 0.0, 0.0, 0.0))
                .bg(gpui::hsla(0.0, 0.0, 0.0, 0.0))
                .text_size(px(10.5))
                .text_color(tokens.text_secondary)
                .when(close_disabled, |this| {
                    this.opacity(tokens.disabled_opacity).cursor_not_allowed()
                })
                .when(!close_disabled, |this| {
                    this.cursor_pointer()
                        .hover(|style| {
                            style
                                .bg(tokens.bg_item_active)
                                .text_color(tokens.text_primary)
                                .border_color(tokens.border)
                        })
                        .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                            cx.stop_propagation();
                            change_mode("choose".to_string(), window, cx);
                        })
                })
                .child(icon(
                    "icons/ui/chevron-left.svg",
                    14.0,
                    tokens.text_secondary,
                ))
                .child("Cambiar método de creación"),
        );
    }
    header_right = header_right.child(close_button);

    let header = div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .w_full()
        .flex_shrink_0()
        .child(
            div()
                .text_size(tokens.font_size_base)
                .font(tokens.font(tokens.font_weight_bold))
                .text_color(tokens.text_primary)
                .child("Crear Instancia"),
        )
        .child(header_right);

    let step = match mode {
        "manual" => animate_step(mode, tab, render_manual(tokens, state, handlers), 0.0),
        "pack" => render_pack(tokens, state, handlers),
        "instance" => animate_step(
            mode,
            tab,
            render_instance_import(tokens, state, handlers),
            320.0,
        ),
        "migration" => animate_step(mode, tab, render_migration(tokens, state, handlers), 320.0),
        _ => animate_step(mode, tab, render_choose(tokens, handlers), 0.0),
    };

    let body = if mode == "pack" {
        div()
            .id("create-instance-body")
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .w_full()
            .overflow_hidden()
            .child(step)
    } else {
        div()
            .id("create-instance-body")
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .w_full()
            .overflow_y_scroll()
            .pr(px(4.0))
            .child(step)
    };

    let footer = if mode == "manual" {
        Some(render_manual_footer(tokens, state, handlers))
    } else {
        None
    };

    let (target_width, target_height) = match mode {
        "manual" => (700.0_f32, 500.0_f32),
        "pack" => (800.0_f32, 680.0_f32),
        "instance" => (700.0_f32, 480.0_f32),
        "migration" => (700.0_f32, 480.0_f32),
        _ => (700.0_f32, 400.0_f32),
    };
    let viewport_width = f32::from(viewport.width);
    let viewport_height = f32::from(viewport.height);
    let max_width = (viewport_width * 0.94).max(320.0);
    let max_height = (viewport_height * 0.9).max(240.0);

    let mut modal = div()
        .id("create-instance-modal")
        .occlude()
        .flex()
        .flex_col()
        .gap(tokens.modal_gap)
        .p(tokens.modal_padding)
        .overflow_hidden()
        .bg(tokens.bg_sidebar)
        .border_1()
        .border_color(tokens.border)
        .rounded(tokens.radius)
        .shadow(vec![tokens.shadow_lg.to_box_shadow()])
        .text_color(tokens.text_primary)
        .font(tokens.font(tokens.font_weight_normal))
        .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
            cx.stop_propagation();
        })
        .on_click(|_event, _window, cx| {
            cx.stop_propagation();
        })
        .child(header);
    if let Some(error) = state.error
        && mode != "migration"
    {
        modal = modal.child(error_banner(tokens, error));
    }
    modal = modal
        .child(body)
        .when_some(footer, |this, footer| this.child(footer));

    let modal = modal
        .with_spring(
            "create-modal-width",
            SpringAnimation::new(SpringConfig::new(320.0, 36.0, 1.0))
                .to(target_width)
                .from(target_width),
            move |this, width| this.w(px(width)).max_w(px(max_width)).flex_shrink_0(),
        )
        .with_spring(
            "create-modal-height",
            SpringAnimation::new(SpringConfig::new(320.0, 36.0, 1.0))
                .to(target_height)
                .from(target_height),
            move |this, height| {
                this.map_element(move |element| {
                    element.h(px(height)).max_h(px(max_height)).min_h(px(0.0))
                })
            },
        );

    div()
        .id("create-instance-overlay")
        .occlude()
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(tokens.bg_overlay)
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == "escape" && !close_disabled {
                cx.stop_propagation();
                close_key(window, cx);
            }
        })
        .on_click(move |_event, window, cx| {
            if !close_disabled {
                cx.stop_propagation();
                close_click(window, cx);
            }
        })
        .child(modal)
        .into_any_element()
}
