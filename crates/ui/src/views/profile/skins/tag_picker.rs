use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    Anchor, App, AppContext, Context, Entity, InteractiveElement, IntoElement, MouseButton,
    MouseDownEvent, ParentElement, Render, SharedString, StatefulInteractiveElement, Styled,
    Window, anchored, deferred, div, point, px,
};

use super::svg_icon;

use crate::components::input::{Checkbox, TextInput};
use crate::services::mosaicary::CatalogTag;
use crate::theme::Tokens;

type ToggleHandler = Rc<dyn Fn(String, &mut Window, &mut App)>;
type ClearHandler = Rc<dyn Fn(&mut Window, &mut App)>;
type AllHandler = Rc<dyn Fn(bool, &mut Window, &mut App)>;

pub struct TagPicker {
    tokens: Tokens,
    tags: Vec<CatalogTag>,
    chosen: Vec<String>,
    most: usize,
    all: bool,
    open: bool,
    query: String,
    search: Entity<TextInput>,
    on_toggle: Option<ToggleHandler>,
    on_clear: Option<ClearHandler>,
    on_all: Option<AllHandler>,
}

impl TagPicker {
    pub fn new(cx: &mut Context<Self>, tokens: Tokens) -> Self {
        let weak = cx.weak_entity();
        let search = {
            let tokens = tokens.clone();
            cx.new(|cx| {
                TextInput::new(cx, tokens, "tag-picker-search", "Buscar etiqueta", "").on_change(
                    move |value, _window, cx| {
                        let value = value.to_string();
                        weak.update(cx, |picker, cx| {
                            picker.query = value;
                            cx.notify();
                        })
                        .ok();
                    },
                )
            })
        };
        Self {
            tokens,
            tags: Vec::new(),
            chosen: Vec::new(),
            most: crate::services::mosaicary::CATALOG_TAGS_MOST,
            all: false,
            open: false,
            query: String::new(),
            search,
            on_toggle: None,
            on_clear: None,
            on_all: None,
        }
    }

    pub fn set_handlers(
        &mut self,
        on_toggle: ToggleHandler,
        on_clear: ClearHandler,
        on_all: AllHandler,
    ) {
        self.on_toggle = Some(on_toggle);
        self.on_clear = Some(on_clear);
        self.on_all = Some(on_all);
    }

    pub fn set_tags(&mut self, tags: Vec<CatalogTag>, cx: &mut Context<Self>) {
        self.tags = tags;
        cx.notify();
    }

    pub fn set_chosen(&mut self, chosen: Vec<String>, cx: &mut Context<Self>) {
        self.chosen = chosen;
        cx.notify();
    }

    pub fn set_all(&mut self, all: bool, cx: &mut Context<Self>) {
        self.all = all;
        cx.notify();
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.tags.clear();
        self.chosen.clear();
        self.all = false;
        self.open = false;
        self.query.clear();
        self.search.update(cx, |input, cx| input.set_value("", cx));
        cx.notify();
    }
}

impl Render for TagPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = self.tokens.clone();
        let viewport = window.viewport_size();
        let summary = if self.chosen.is_empty() {
            "Cualquiera".to_string()
        } else if self.chosen.len() <= 2 {
            self.chosen.join(", ")
        } else {
            format!("{} elegidas", self.chosen.len())
        };
        let empty = self.chosen.is_empty();
        let open = self.open;
        let trigger = div()
            .id("tag-picker-trigger")
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.0))
            .w_full()
            .min_h(px(38.0))
            .px(px(12.0))
            .py(px(8.0))
            .font(tokens.font(tokens.font_weight_medium))
            .text_size(tokens.font_size_sm)
            .text_color(tokens.text_primary)
            .border_1()
            .border_color(if open { tokens.accent } else { tokens.border })
            .rounded(tokens.radius)
            .when(open, |this| this.bg(tokens.surface_hover))
            .when(!open, |this| this.bg(tokens.bg_card))
            .shadow(vec![tokens.shadow_sm.to_box_shadow()])
            .cursor_pointer()
            .hover(|style| style.border_color(tokens.accent).bg(tokens.surface_hover))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _event: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    if this.open {
                        this.open = false;
                    } else {
                        this.query.clear();
                        this.search.update(cx, |input, cx| input.set_value("", cx));
                        this.open = true;
                    }
                    cx.notify();
                }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_color(if empty {
                        tokens.text_secondary
                    } else {
                        tokens.text_primary
                    })
                    .child(summary),
            )
            .child(svg_icon(
                "icons/ui/chevron-down.svg",
                16.0,
                tokens.text_secondary,
            ));
        let mut root = div().w_full().min_w(px(0.0)).child(trigger);
        if open {
            let backdrop_id = SharedString::from("tag-picker-backdrop");
            root = root.child(
                deferred(
                    anchored()
                        .anchor(Anchor::TopLeft)
                        .position(point(px(0.0), px(0.0)))
                        .snap_to_window()
                        .child(
                            div()
                                .id(backdrop_id)
                                .w(viewport.width)
                                .h(viewport.height)
                                .occlude()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _event: &MouseDownEvent, _window, cx| {
                                        this.open = false;
                                        cx.notify();
                                    }),
                                ),
                        ),
                )
                .with_priority(1998),
            );
            let query = self.query.trim().to_lowercase();
            let shown: Vec<CatalogTag> = self
                .tags
                .iter()
                .filter(|one| query.is_empty() || one.tag.to_lowercase().contains(&query))
                .cloned()
                .collect();
            let mut head = div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .pb(px(6.0))
                .child(div().flex_1().min_w(px(0.0)).child(self.search.clone()));
            if !self.chosen.is_empty() {
                let clear = self.on_clear.clone();
                let mut clear_button = div()
                    .id("tag-picker-clear")
                    .flex_shrink_0()
                    .text_size(px(10.08))
                    .text_color(tokens.accent)
                    .cursor_pointer()
                    .child("Quitar todas");
                if let Some(clear) = clear {
                    clear_button =
                        clear_button.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                            cx.stop_propagation();
                            clear(window, cx);
                        });
                }
                head = head.child(clear_button);
            }
            let mut panel = div()
                .id("tag-picker-panel")
                .flex()
                .flex_col()
                .w_full()
                .min_w(px(240.0))
                .max_h(px(320.0))
                .p(px(6.0))
                .bg(tokens.surface_dropdown)
                .border_1()
                .border_color(tokens.border)
                .rounded(tokens.radius)
                .shadow(vec![tokens.shadow_lg.to_box_shadow()])
                .occlude()
                .on_mouse_down(MouseButton::Left, |_event, _window, cx| {
                    cx.stop_propagation();
                })
                .child(head);
            if self.chosen.len() > 1 {
                let on_all = self.on_all.clone();
                let toggle_all: Rc<dyn Fn(bool, &mut Window, &mut App)> = match on_all {
                    Some(handler) => handler,
                    None => Rc::new(|_, _, _| {}),
                };
                panel = panel.child(
                    div().px(px(8.0)).pb(px(8.0)).child(
                        Checkbox::new("tag-picker-all", self.all)
                            .label("Que lleven todas a la vez")
                            .on_toggle(move |next, window, cx| toggle_all(next, window, cx))
                            .render(&tokens),
                    ),
                );
            }
            let mut options = div()
                .id("tag-picker-options")
                .flex()
                .flex_col()
                .min_h(px(0.0))
                .max_h(px(240.0))
                .overflow_y_scroll();
            if shown.is_empty() {
                options = options.child(
                    div()
                        .px(px(8.0))
                        .py(px(10.0))
                        .text_size(px(10.5))
                        .text_color(tokens.text_muted)
                        .child("Ninguna etiqueta coincide."),
                );
            }
            for (index, one) in shown.iter().enumerate() {
                let on = self.chosen.contains(&one.tag);
                let disabled = !on && self.chosen.len() >= self.most;
                let mut option = div()
                    .id(SharedString::from(format!("tag-option-{index}")))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .w_full()
                    .min_h(px(32.0))
                    .px(px(8.0))
                    .py(px(6.0))
                    .border_1()
                    .border_color(if on {
                        tokens.accent_rgb.with_alpha(0.25)
                    } else {
                        gpui::hsla(0.0, 0.0, 0.0, 0.0)
                    })
                    .rounded(tokens.radius_sm)
                    .text_size(tokens.font_size_sm)
                    .text_color(if on {
                        tokens.text_primary
                    } else {
                        tokens.text_secondary
                    })
                    .when(on, |this| this.bg(tokens.accent_rgb.with_alpha(0.12)))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(14.0))
                            .flex_shrink_0()
                            .border_1()
                            .border_color(tokens.border)
                            .rounded(px(3.0))
                            .text_color(tokens.accent)
                            .when(on, |this| {
                                this.child(svg_icon("icons/ui/check.svg", 10.0, tokens.accent))
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(one.tag.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(9.8))
                            .text_color(tokens.text_muted)
                            .child(one.count.to_string()),
                    );
                if disabled {
                    option = option.opacity(tokens.disabled_opacity).cursor_not_allowed();
                } else {
                    option = option.cursor_pointer().hover(|style| {
                        style
                            .bg(tokens.surface_hover)
                            .text_color(tokens.text_primary)
                    });
                    if let Some(handler) = self.on_toggle.clone() {
                        let tag = one.tag.clone();
                        option =
                            option.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                                cx.stop_propagation();
                                handler(tag.clone(), window, cx);
                            });
                    }
                }
                options = options.child(option);
            }
            panel = panel.child(options);
            root = root.child(
                deferred(
                    anchored()
                        .anchor(Anchor::BottomLeft)
                        .snap_to_window_with_margin(px(8.0))
                        .child(panel),
                )
                .with_priority(2000),
            );
        }
        root
    }
}
