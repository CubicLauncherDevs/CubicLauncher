use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Entity, FontWeight, Hsla, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Pixels, SharedString, StatefulInteractiveElement, Styled, Window, div, px, svg,
};

use crate::components::Collapsible;
use crate::components::input::TextInput;
use crate::components::select::Select;
use crate::components::textarea::TextArea;
use crate::theme::Tokens;

mod advanced;
mod general;
mod installation;
mod options;
pub mod version_selector;

const SECTION_TITLES: [&str; 4] = ["General", "Instalación", "Avanzado", "options.txt"];
const SECTION_ICONS: [&str; 4] = [
    "icons/nav/settings.svg",
    "icons/ui/download.svg",
    "icons/instance/terminal.svg",
    "icons/nav/sliders.svg",
];
const SECTION_IDS: [&str; 4] = [
    "instance-drawer-general",
    "instance-drawer-installation",
    "instance-drawer-advanced",
    "instance-drawer-options",
];

pub struct InstanceDrawerState<'a> {
    pub tokens: &'a Tokens,
    pub instance_name: &'a str,
    pub name_input: &'a Entity<TextInput>,
    pub selected_icon: Option<&'a str>,
    pub hovered_loader: Option<&'a str>,
    pub loader: &'a str,
    pub mc_version: &'a str,
    pub loader_version: &'a str,
    pub mc_select: &'a Entity<Select>,
    pub loader_select: &'a Entity<Select>,
    pub versions_loading: bool,
    pub versions_error: Option<&'a str>,
    pub version_installed: bool,
    pub repairing: bool,
    pub use_overrides: bool,
    pub java_select: &'a Entity<Select>,
    pub jvm_args: &'a Entity<TextArea>,
    pub min_mem: &'a Entity<TextInput>,
    pub max_mem: &'a Entity<TextInput>,
    pub saving: bool,
    pub version_valid: bool,
    pub sections: [bool; 4],
    pub options_profile_select: &'a Entity<Select>,
    pub options_auto_apply: bool,
    pub options_busy: bool,
    pub options_running: bool,
    /// The "Aplicar ahora" button needs to know whether there is a selected profile.
    pub options_has_profile: bool,
    pub options_show_save_form: bool,
    pub options_new_name: &'a Entity<TextInput>,
    pub jar_loading: bool,
    pub jar_working: bool,
    pub jar_error: Option<&'a str>,
    pub jar_config: Option<&'a crate::services::minecraft_jar::MinecraftJarConfig>,
    pub instance_running: bool,
    pub error: Option<&'a str>,
}

pub struct InstanceDrawerHandlers {
    pub on_close: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_toggle_section: Rc<dyn Fn(usize, &mut Window, &mut App)>,
    pub on_select_icon: Rc<dyn Fn(Option<String>, &mut Window, &mut App)>,
    pub on_upload_icon: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_select_loader: Rc<dyn Fn(String, &mut Window, &mut App)>,
    pub on_hover_loader: Rc<dyn Fn(String, bool, &mut Window, &mut App)>,
    pub on_repair: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_toggle_overrides: Rc<dyn Fn(bool, &mut Window, &mut App)>,
    pub on_java_change: Rc<dyn Fn(String, &mut Window, &mut App)>,
    pub on_min_mem_step: Rc<dyn Fn(f32, &mut Window, &mut App)>,
    pub on_max_mem_step: Rc<dyn Fn(f32, &mut Window, &mut App)>,
    pub on_options_auto_apply: Rc<dyn Fn(bool, &mut Window, &mut App)>,
    pub on_options_apply_now: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_options_start_save: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_options_cancel_save: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_options_save_current: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_jar_retry: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_jar_add: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_jar_replace: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_jar_restore: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_jar_toggle: Rc<dyn Fn(String, bool, &mut Window, &mut App)>,
    pub on_jar_move: Rc<dyn Fn(String, i32, &mut Window, &mut App)>,
    pub on_jar_remove: Rc<dyn Fn(String, &mut Window, &mut App)>,
    pub on_save: Rc<dyn Fn(&mut Window, &mut App)>,
}

#[derive(Clone, Copy)]
pub(super) enum DrawerButtonKind {
    Primary,
    Secondary,
    DangerSmall,
    Action,
}

pub(super) fn drawer_button(
    tokens: &Tokens,
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    kind: DrawerButtonKind,
    disabled: bool,
    on_click: Rc<dyn Fn(&mut Window, &mut App)>,
) -> AnyElement {
    let id: SharedString = id.into();
    let label: SharedString = label.into();
    type ButtonStyle = (
        Pixels,
        Pixels,
        f32,
        FontWeight,
        Option<Hsla>,
        Option<Hsla>,
        Hsla,
        Option<Hsla>,
        Option<Hsla>,
        Option<Hsla>,
    );
    let style: ButtonStyle = match kind {
        DrawerButtonKind::Primary => (
            px(16.0),
            px(8.0),
            12.0,
            tokens.font_weight_bold,
            Some(tokens.accent),
            None,
            tokens.accent_text,
            Some(tokens.accent_hover),
            None,
            None,
        ),
        DrawerButtonKind::Secondary => (
            px(16.0),
            px(8.0),
            12.0,
            tokens.font_weight_medium,
            None,
            Some(tokens.border),
            tokens.text_secondary,
            Some(tokens.bg_item_active),
            None,
            Some(tokens.text_primary),
        ),
        DrawerButtonKind::DangerSmall => (
            px(10.0),
            px(6.0),
            12.0,
            tokens.font_weight_medium,
            Some(tokens.error_rgb.with_alpha(0.1)),
            Some(tokens.error_rgb.with_alpha(0.25)),
            tokens.error,
            Some(tokens.error_rgb.with_alpha(0.18)),
            None,
            None,
        ),
        DrawerButtonKind::Action => (
            px(12.0),
            px(8.0),
            11.2,
            tokens.font_weight_normal,
            Some(tokens.bg_input),
            Some(tokens.border),
            tokens.text_primary,
            None,
            Some(tokens.accent),
            None,
        ),
    };
    let (
        padding_x,
        padding_y,
        font_size,
        weight,
        bg,
        border,
        text_color,
        hover_bg,
        hover_border,
        hover_text,
    ) = style;

    let base = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .px(padding_x)
        .py(padding_y)
        .rounded(tokens.radius_sm)
        .text_size(px(font_size))
        .font(tokens.font(weight))
        .text_color(text_color)
        .when_some(bg, |this, color| this.bg(color))
        .when_some(border, |this, color| this.border_1().border_color(color));

    if disabled {
        return base
            .opacity(tokens.disabled_opacity)
            .cursor_not_allowed()
            .child(label)
            .into_any_element();
    }

    base.cursor_pointer()
        .hover(move |style| {
            let style = match hover_bg {
                Some(color) => style.bg(color),
                None => style,
            };
            let style = match hover_border {
                Some(color) => style.border_color(color),
                None => style,
            };
            match hover_text {
                Some(color) => style.text_color(color),
                None => style,
            }
        })
        .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
            cx.stop_propagation();
            on_click(window, cx);
        })
        .child(label)
        .into_any_element()
}

pub(super) fn field_label(tokens: &Tokens, text: impl Into<SharedString>) -> gpui::Div {
    let text: SharedString = text.into();
    div()
        .mb(px(6.0))
        .text_size(px(11.2))
        .text_color(tokens.text_secondary)
        .child(text)
}

pub(super) fn hint_text(tokens: &Tokens, text: impl Into<SharedString>) -> gpui::Div {
    let text: SharedString = text.into();
    div()
        .text_size(px(10.5))
        .text_color(tokens.text_muted)
        .line_height(px(15.75))
        .child(text)
}

pub(super) fn checkbox_box(tokens: &Tokens, checked: bool, size: f32) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .size(px(size))
        .flex_shrink_0()
        .bg(if checked {
            tokens.accent
        } else {
            tokens.bg_input
        })
        .border_1()
        .border_color(if checked {
            tokens.accent
        } else {
            tokens.border
        })
        .rounded(tokens.radius_sm)
        .when(checked, |this| {
            this.child(
                div()
                    .text_size(px(if size < 17.0 { 9.0 } else { 11.0 }))
                    .font(tokens.font(FontWeight::EXTRA_BOLD))
                    .text_color(tokens.accent_text)
                    .child("✓"),
            )
        })
}

pub(super) fn checkbox_row(
    tokens: &Tokens,
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    checked: bool,
    disabled: bool,
    on_toggle: impl Fn(bool, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let next = !checked;
    let row = div()
        .id(id.into())
        .flex()
        .items_center()
        .gap(px(12.0))
        .text_color(tokens.text_secondary)
        .child(checkbox_box(tokens, checked, 18.0))
        .child(div().text_size(px(11.9)).child(label.into()));

    if disabled {
        row.cursor_not_allowed().into_any_element()
    } else {
        row.cursor_pointer()
            .hover(|style| style.text_color(tokens.text_primary))
            .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                on_toggle(next, window, cx);
            })
            .into_any_element()
    }
}

fn section_height(index: usize, state: &InstanceDrawerState) -> f32 {
    match index {
        0 => 200.0,
        1 => {
            let mods = state
                .jar_config
                .map(|config| config.mods.len() as f32)
                .unwrap_or(0.0);
            let extras = if state.instance_running { 24.0 } else { 0.0 }
                + if state.jar_loading { 24.0 } else { 0.0 }
                + if state.jar_error.is_some() { 50.0 } else { 0.0 }
                + if state.jar_working { 24.0 } else { 0.0 }
                + if state.version_installed { 30.0 } else { 0.0 };
            640.0 + mods * 48.0 + extras
        }
        2 => 500.0,
        3 => {
            320.0
                + if state.options_show_save_form {
                    170.0
                } else {
                    0.0
                }
        }
        _ => 360.0,
    }
}

fn section_shell(
    tokens: &Tokens,
    index: usize,
    state: &InstanceDrawerState,
    handlers: &InstanceDrawerHandlers,
    content: AnyElement,
) -> AnyElement {
    let on_toggle = handlers.on_toggle_section.clone();
    let collapsible = Collapsible::new(SECTION_IDS[index], SECTION_TITLES[index])
        .icon(SECTION_ICONS[index])
        .open(state.sections[index])
        .content_visible(true)
        .content_height(section_height(index, state))
        .divider(index + 1 < SECTION_TITLES.len())
        .on_toggle(move |_new_open, _event, window, cx| on_toggle(index, window, cx))
        .render(tokens, || content);
    div()
        .w_full()
        .flex_shrink_0()
        .overflow_hidden()
        .child(collapsible)
        .into_any_element()
}

fn error_banner(tokens: &Tokens, message: &str) -> AnyElement {
    div()
        .w_full()
        .p(px(10.0))
        .rounded(tokens.radius_sm)
        .border_1()
        .border_color(tokens.error_rgb.with_alpha(0.2))
        .bg(tokens.error_rgb.with_alpha(0.1))
        .text_size(px(11.2))
        .font(tokens.font(FontWeight(500.0)))
        .text_color(tokens.error)
        .child(message.to_string())
        .into_any_element()
}

fn skeleton_block(tokens: &Tokens, width: Pixels, height: f32) -> AnyElement {
    div()
        .w(width)
        .h(px(height))
        .rounded(tokens.radius_sm)
        .bg(tokens.surface_raised)
        .into_any_element()
}

fn skeleton_full_block(tokens: &Tokens, height: f32) -> AnyElement {
    div()
        .w_full()
        .h(px(height))
        .rounded(tokens.radius_sm)
        .bg(tokens.surface_raised)
        .into_any_element()
}

pub fn render_skeleton(tokens: &Tokens) -> AnyElement {
    let header = div()
        .flex()
        .items_center()
        .justify_between()
        .px(px(20.0))
        .pt(px(20.0))
        .pb(px(10.0))
        .bg(tokens.bg_sidebar)
        .child(skeleton_block(tokens, px(160.0), 18.0))
        .child(skeleton_block(tokens, px(22.0), 22.0));

    let groups = (0..4usize).map(|group| {
        let field_count = if group < 2 { 3 } else { 2 };
        let fields = (0..field_count).map(|field| {
            let control_height = match field {
                0 | 1 => 34.0,
                _ => 22.0,
            };
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(skeleton_block(tokens, px(90.0), 10.0))
                .child(skeleton_full_block(tokens, control_height))
                .into_any_element()
        });
        div()
            .flex()
            .flex_col()
            .w_full()
            .mb(px(16.0))
            .border_1()
            .border_color(tokens.border)
            .rounded(tokens.radius_sm)
            .overflow_hidden()
            .bg(tokens.bg_card)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .p(px(10.0))
                    .border_b_1()
                    .border_color(tokens.border)
                    .child(skeleton_block(tokens, px(16.0), 16.0))
                    .child(skeleton_block(tokens, px(150.0), 12.0))
                    .child(
                        div()
                            .ml_auto()
                            .child(skeleton_block(tokens, px(14.0), 14.0)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .px(px(10.0))
                    .py(px(12.0))
                    .children(fields),
            )
            .into_any_element()
    });

    let scroll = div()
        .id("instance-drawer-skeleton-scroll")
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .w_full()
        .overflow_y_scroll()
        .px(px(16.0))
        .py(px(12.0))
        .children(groups);

    let footer = div()
        .w_full()
        .flex_shrink_0()
        .border_t_1()
        .border_color(tokens.border)
        .px(px(20.0))
        .py(px(12.0))
        .child(
            div()
                .w_full()
                .h(px(38.0))
                .rounded(tokens.radius_sm)
                .bg(tokens.surface_raised),
        );

    div()
        .size_full()
        .flex()
        .flex_col()
        .bg(tokens.bg_sidebar)
        .child(header)
        .child(scroll)
        .child(footer)
        .into_any_element()
}

pub fn render(
    tokens: &Tokens,
    state: &InstanceDrawerState,
    handlers: &InstanceDrawerHandlers,
) -> AnyElement {
    let close = handlers.on_close.clone();
    let header = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .px(px(20.0))
        .pt(px(20.0))
        .pb(px(10.0))
        .bg(tokens.bg_sidebar)
        .child(
            div()
                .flex_1()
                .min_w(px(0.0))
                .text_size(px(15.4))
                .font(tokens.font(tokens.font_weight_medium))
                .text_color(tokens.text_primary)
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .child(state.instance_name.to_string()),
        )
        .child(
            div()
                .id("instance-drawer-close")
                .flex()
                .items_center()
                .justify_center()
                .flex_shrink_0()
                .size(px(28.0))
                .rounded(tokens.radius_sm)
                .cursor_pointer()
                .hover(|style| style.bg(tokens.surface_hover))
                .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                    cx.stop_propagation();
                    close(window, cx);
                })
                .child(
                    svg()
                        .path("icons/ui/close.svg")
                        .size(px(18.0))
                        .text_color(tokens.text_muted),
                ),
        );

    let group = div()
        .flex()
        .flex_col()
        .w_full()
        .flex_shrink_0()
        .mb(px(16.0))
        .border_1()
        .border_color(tokens.border)
        .rounded(tokens.radius_sm)
        .overflow_hidden()
        .child(section_shell(
            tokens,
            0,
            state,
            handlers,
            general::render(tokens, state, handlers),
        ))
        .child(section_shell(
            tokens,
            1,
            state,
            handlers,
            installation::render(tokens, state, handlers),
        ))
        .child(section_shell(
            tokens,
            2,
            state,
            handlers,
            advanced::render(tokens, state, handlers),
        ))
        .child(section_shell(
            tokens,
            3,
            state,
            handlers,
            options::render(tokens, state, handlers),
        ));

    let scroll = div()
        .id("instance-drawer-scroll")
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .w_full()
        .overflow_y_scroll()
        .child(group);

    let save_disabled = state.saving || state.repairing || !state.version_valid;
    let save_handler = handlers.on_save.clone();
    let save_label = if state.saving {
        "Guardando..."
    } else {
        "Guardar Ajustes"
    };
    let save_base = div()
        .id("instance-drawer-save")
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
        .shadow(vec![tokens.shadow_sm.to_box_shadow()]);
    let save_button = if save_disabled {
        save_base
            .opacity(tokens.disabled_opacity)
            .cursor_not_allowed()
            .child(save_label)
            .into_any_element()
    } else {
        save_base
            .cursor_pointer()
            .hover(|style| style.bg(tokens.bg_item_active))
            .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                save_handler(window, cx);
            })
            .child(save_label)
            .into_any_element()
    };
    let footer = div()
        .w_full()
        .flex_shrink_0()
        .border_t_1()
        .border_color(tokens.border)
        .px(px(20.0))
        .py(px(12.0))
        .child(save_button);

    let mut root = div()
        .size_full()
        .flex()
        .flex_col()
        .bg(tokens.bg_sidebar)
        .child(header);

    if let Some(error) = state.error {
        root = root.child(
            div()
                .px(px(16.0))
                .pt(px(12.0))
                .child(error_banner(tokens, error)),
        );
    }

    root.child(scroll).child(footer).into_any_element()
}
