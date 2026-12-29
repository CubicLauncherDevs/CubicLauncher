use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, AnyElement, ElementId, InteractiveElement, IntoElement, MouseButton,
    ParentElement, SharedString, Styled, div, px, svg,
};

use crate::callbacks::*;
use crate::theme::Tokens;

#[derive(Clone)]
pub struct ContextMenuTarget {
    pub uuid: String,
    pub pinned: bool,
    pub x: f32,
    pub y: f32,
}

pub struct ContextMenuHandlers {
    pub on_pin: Callback1<bool>,
    pub on_edit: Callback,
    pub on_open_folder: Callback,
    pub on_export: Callback,
    pub on_export_mrpack: Callback,
    pub on_shortcut: Callback,
    pub on_delete: Callback,
    pub on_close: Callback,
}

const MENU_WIDTH: f32 = 220.0;
const MENU_HEIGHT: f32 = 252.0;

fn item(
    tokens: &Tokens,
    id: String,
    icon_path: &'static str,
    label: &'static str,
    danger: bool,
    close: Callback,
    action: Callback,
) -> AnyElement {
    let color = if danger {
        tokens.error
    } else {
        tokens.text_primary
    };
    let hover_bg = if danger {
        tokens.error_rgb.with_alpha(0.12)
    } else {
        tokens.surface_hover
    };
    div()
        .id(SharedString::from(id))
        .flex()
        .items_center()
        .gap(px(10.0))
        .w_full()
        .px(px(10.0))
        .py(px(7.0))
        .rounded(tokens.radius_sm)
        .text_size(tokens.font_size_sm)
        .font(tokens.font(tokens.font_weight_medium))
        .text_color(color)
        .cursor_pointer()
        .hover(move |style| style.bg(hover_bg))
        .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
            cx.stop_propagation();
            action(window, cx);
            close(window, cx);
        })
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .w(px(16.0))
                .flex_shrink_0()
                .opacity(0.85)
                .child(svg().path(icon_path).size(px(14.0)).text_color(color)),
        )
        .child(
            div()
                .min_w(px(0.0))
                .flex_1()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(label),
        )
        .into_any_element()
}

pub fn render(
    tokens: &Tokens,
    target: &ContextMenuTarget,
    viewport: gpui::Size<gpui::Pixels>,
    handlers: &ContextMenuHandlers,
) -> AnyElement {
    let width = f32::from(viewport.width);
    let height = f32::from(viewport.height);
    let x = target.x.clamp(8.0, (width - MENU_WIDTH - 8.0).max(8.0));
    let y = target.y.clamp(8.0, (height - MENU_HEIGHT - 8.0).max(8.0));
    let close = handlers.on_close.clone();
    let close_backdrop = handlers.on_close.clone();
    let close_backdrop_right = handlers.on_close.clone();
    let close_escape = handlers.on_close.clone();

    let pin_label = if target.pinned { "Desanclar" } else { "Anclar" };
    let pin = handlers.on_pin.clone();
    let pinned = target.pinned;
    let edit = handlers.on_edit.clone();
    let open_folder = handlers.on_open_folder.clone();
    let export = handlers.on_export.clone();
    let export_mrpack = handlers.on_export_mrpack.clone();
    let shortcut = handlers.on_shortcut.clone();
    let delete = handlers.on_delete.clone();

    let menu = div()
        .id("instance-context-menu")
        .occlude()
        .absolute()
        .left(px(x))
        .top(px(y))
        .w(px(MENU_WIDTH))
        .max_w(px(240.0))
        .p(px(5.0))
        .flex()
        .flex_col()
        .bg(tokens.surface_dropdown)
        .border_1()
        .border_color(tokens.border)
        .rounded(tokens.radius)
        .shadow(vec![tokens.shadow_floating.to_box_shadow()])
        .text_color(tokens.text_primary)
        .font(tokens.font(tokens.font_weight_normal))
        .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
            cx.stop_propagation();
        })
        .on_mouse_down(MouseButton::Right, |_event, _window, cx| {
            cx.stop_propagation();
        })
        .on_key_down(move |event: &gpui::KeyDownEvent, window, cx| {
            if event.keystroke.key == "escape" {
                cx.stop_propagation();
                close_escape(window, cx);
            }
        })
        .child(item(
            tokens,
            "instance-ctx-pin".to_string(),
            "icons/ui/pin.svg",
            pin_label,
            false,
            close.clone(),
            Rc::new(move |window, cx| pin(!pinned, window, cx)),
        ))
        .child(item(
            tokens,
            "instance-ctx-edit".to_string(),
            "icons/nav/edit.svg",
            "Editar",
            false,
            close.clone(),
            edit,
        ))
        .child(item(
            tokens,
            "instance-ctx-folder".to_string(),
            "icons/instance/folder.svg",
            "Abrir carpeta",
            false,
            close.clone(),
            open_folder,
        ))
        .child(item(
            tokens,
            "instance-ctx-export".to_string(),
            "icons/ui/download.svg",
            "Exportar",
            false,
            close.clone(),
            export,
        ))
        .child(item(
            tokens,
            "instance-ctx-export-mrpack".to_string(),
            "icons/ui/upload.svg",
            "Exportar a .mrpack…",
            false,
            close.clone(),
            export_mrpack,
        ))
        .child(item(
            tokens,
            "instance-ctx-shortcut".to_string(),
            "icons/instance/external-link.svg",
            "Acceso directo…",
            false,
            close.clone(),
            shortcut,
        ))
        .child(div().h(px(1.0)).mx(px(6.0)).my(px(4.0)).bg(tokens.border))
        .child(item(
            tokens,
            "instance-ctx-delete".to_string(),
            "icons/ui/trash.svg",
            "Eliminar",
            true,
            close,
            delete,
        ))
        .with_animation(
            ElementId::Name(SharedString::from(format!(
                "instance-context-menu-anim-{}",
                target.uuid
            ))),
            Animation::new(Duration::from_millis(120)),
            move |this, progress| this.top(px(y - 4.0 * progress)).opacity(progress),
        );

    div()
        .id("instance-context-backdrop")
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .size_full()
        .occlude()
        .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
            cx.stop_propagation();
            close_backdrop(window, cx);
        })
        .on_mouse_down(MouseButton::Right, move |_event, window, cx| {
            cx.stop_propagation();
            close_backdrop_right(window, cx);
        })
        .child(menu)
        .into_any_element()
}
