use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::{
    Animation, AnimationExt, AnyElement, App, BoxShadow, Div, Entity, Hsla, InteractiveElement,
    IntoElement, MouseButton, ObjectFit, ParentElement, ScrollDelta, ScrollEvent, SharedString,
    Stateful, StatefulInteractiveElement, Styled, StyledImage, TimedTransformation, Transformation,
    Window, canvas, div, img, point, px, relative, svg,
};

use crate::components::input::TextInput;
use crate::components::select::Select;
use crate::services::market_types::{
    ContentType, LocalOperationReport, LocalSort, LocalSourceFilter, LocalStatusFilter,
    MarketFilters, MarketProject, MarketSort, MarketSource, ModDto, ModOwnership, ModUpdateReport,
    UpdatePhase,
};
use crate::theme::Tokens;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarketView {
    List,
    Cards,
}

pub struct MarketCatalogProps<'a> {
    pub tokens: &'a Tokens,
    pub content_type: ContentType,
    pub filters: &'a MarketFilters,
    pub query: &'a Entity<TextInput>,
    pub sort_select: &'a Entity<Select>,
    pub category_select: &'a Entity<Select>,
    pub local_source_select: &'a Entity<Select>,
    pub items: &'a [MarketProject],
    pub total: u64,
    pub loading: bool,
    pub loading_more: bool,
    pub has_more: bool,
    pub error: Option<&'a str>,
    pub selected_id: Option<&'a str>,
    pub view: MarketView,
    pub icons: &'a HashMap<String, Arc<gpui::RenderImage>>,
    pub checked_files: &'a HashSet<String>,
    pub has_modpack: bool,
    pub local_count: usize,
    pub updatable_count: usize,
    pub instance_busy: bool,
    pub local_busy: bool,
    pub quick_install_busy: bool,
    pub quick_installing_key: Option<&'a str>,
    pub quick_errors: &'a HashMap<String, String>,
    pub local_report: Option<&'a LocalOperationReport>,
    pub update_report: Option<&'a ModUpdateReport>,
    pub mod_update_busy: bool,
    pub updating_file: Option<&'a str>,
    pub empty_title: &'a str,
    pub empty_subtitle: &'a str,
    pub available_width: f32,
    pub failure_report_open: bool,
    pub scroll: f32,
    pub viewport_height: f32,
}

pub struct MarketCatalogHandlers {
    pub on_source_change: Rc<dyn Fn(MarketSource, &mut Window, &mut App)>,
    pub on_search: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_retry: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_load_more: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_clear_filters: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_clear_query: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_select_project: Rc<dyn Fn(String, &mut Window, &mut App)>,
    pub on_install: Rc<dyn Fn(String, &mut Window, &mut App)>,
    pub on_open_url: Rc<dyn Fn(String, &mut Window, &mut App)>,
    pub on_toggle_checked: Rc<dyn Fn(String, &mut Window, &mut App)>,
    pub on_delete_local: Rc<dyn Fn(String, &mut Window, &mut App)>,
    pub on_toggle_local: Rc<dyn Fn(String, &mut Window, &mut App)>,
    pub on_update_local: Rc<dyn Fn(String, &mut Window, &mut App)>,
    pub on_update_all: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_cancel_updates: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_add_files: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_open_folder: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_refresh: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_set_view: Rc<dyn Fn(MarketView, &mut Window, &mut App)>,
    pub on_select_all: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_clear_selection: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_ownership_change: Rc<dyn Fn(ModOwnership, &mut Window, &mut App)>,
    pub on_status_change: Rc<dyn Fn(LocalStatusFilter, &mut Window, &mut App)>,
    pub on_batch_action: Rc<dyn Fn(&'static str, &mut Window, &mut App)>,
    pub on_copy_failures: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_toggle_failures_report: Rc<dyn Fn(&mut Window, &mut App)>,
    pub on_catalog_scroll: Rc<dyn Fn(f32, f32, &mut Window, &mut App)>,
    pub on_catalog_measure: Rc<dyn Fn(f32, &mut Window, &mut App)>,
}

pub fn project_install_key(project: &MarketProject) -> String {
    format!("{}:{}", project.source.as_str(), project.owner_project_id())
}

fn project_icon(
    project: &MarketProject,
    icons: &HashMap<String, Arc<gpui::RenderImage>>,
) -> Option<Arc<gpui::RenderImage>> {
    if let Some(image) = project.icon_image.as_ref() {
        return Some(image.clone());
    }
    if let Some(url) = project.icon_url.as_ref()
        && let Some(image) = icons.get(url)
    {
        return Some(image.clone());
    }
    if let Some(installed) = project.installed.as_ref() {
        if let Some(image) = installed.icon_image.as_ref() {
            return Some(image.clone());
        }
        if let Some(image) = icons.get(&format!("local:{}", installed.filename)) {
            return Some(image.clone());
        }
    }
    None
}

fn spinner(color: Hsla) -> AnyElement {
    svg()
        .path("icons/ui/loader.svg")
        .size(px(14.0))
        .text_color(color)
        .with_timed_transformation(TimedTransformation::rotation(
            Duration::from_millis(700),
            Transformation::default(),
        ))
        .into_any_element()
}

fn svg_icon(path: &'static str, size: f32, color: Hsla) -> AnyElement {
    svg()
        .path(path)
        .size(px(size))
        .text_color(color)
        .into_any_element()
}

fn source_label(source: MarketSource) -> &'static str {
    match source {
        MarketSource::Modrinth => "Modrinth",
        MarketSource::CurseForge => "CurseForge",
        MarketSource::Local => "Local",
    }
}

fn format_downloads(count: u64) -> String {
    if count >= 1_000_000 {
        format!("{:.1}M", count as f64 / 1_000_000.0)
    } else if count >= 1_000 {
        format!("{:.1}K", count as f64 / 1_000.0)
    } else {
        count.to_string()
    }
}

fn source_icon(source: MarketSource, tokens: &Tokens) -> AnyElement {
    match source {
        MarketSource::Modrinth => img("images/instances/modth.png")
            .object_fit(ObjectFit::Contain)
            .size(px(15.0))
            .into_any_element(),
        MarketSource::CurseForge => img("images/instances/curseforge.png")
            .object_fit(ObjectFit::Contain)
            .size(px(15.0))
            .into_any_element(),
        MarketSource::Local => svg_icon("icons/instance/folder.svg", 15.0, tokens.text_secondary),
    }
}

fn transparent() -> Hsla {
    gpui::hsla(0.0, 0.0, 0.0, 0.0)
}

fn toolbar_button(tokens: &Tokens, id: impl Into<SharedString>, disabled: bool) -> Stateful<Div> {
    div()
        .id(id.into())
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .min_h(px(34.0))
        .px(px(10.0))
        .py(px(7.0))
        .rounded(tokens.radius_sm)
        .border_1()
        .border_color(tokens.border)
        .bg(tokens.bg_card)
        .text_size(px(11.2))
        .line_height(px(13.44))
        .text_color(tokens.text_primary)
        .when(disabled, |this| {
            this.opacity(tokens.disabled_opacity).cursor_not_allowed()
        })
        .when(!disabled, |this| {
            this.cursor_pointer().hover(|style| {
                style
                    .border_color(tokens.border_hover)
                    .bg(tokens.surface_hover)
            })
        })
}

fn primary_toolbar_button(
    tokens: &Tokens,
    id: impl Into<SharedString>,
    disabled: bool,
) -> Stateful<Div> {
    div()
        .id(id.into())
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .min_h(px(34.0))
        .px(px(10.0))
        .py(px(7.0))
        .rounded(tokens.radius_sm)
        .border_1()
        .border_color(tokens.accent)
        .bg(tokens.accent)
        .text_size(px(11.2))
        .line_height(px(13.44))
        .font(tokens.font(tokens.font_weight_medium))
        .text_color(tokens.accent_text)
        .when(disabled, |this| {
            this.opacity(tokens.disabled_opacity).cursor_not_allowed()
        })
        .when(!disabled, |this| {
            this.cursor_pointer().hover(|style| {
                style
                    .bg(tokens.accent_hover)
                    .border_color(tokens.accent_hover)
            })
        })
}

fn danger_toolbar_button(
    tokens: &Tokens,
    id: impl Into<SharedString>,
    disabled: bool,
) -> Stateful<Div> {
    div()
        .id(id.into())
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .min_h(px(34.0))
        .px(px(10.0))
        .py(px(7.0))
        .rounded(tokens.radius_sm)
        .border_1()
        .border_color(tokens.border)
        .bg(tokens.bg_card)
        .text_size(px(11.2))
        .line_height(px(13.44))
        .text_color(tokens.error)
        .when(disabled, |this| {
            this.opacity(tokens.disabled_opacity).cursor_not_allowed()
        })
        .when(!disabled, |this| {
            this.cursor_pointer().hover(|style| {
                style
                    .border_color(tokens.error)
                    .bg(tokens.error_rgb.with_alpha(0.10))
            })
        })
}

fn item_action_button(
    tokens: &Tokens,
    id: impl Into<SharedString>,
    disabled: bool,
    danger: bool,
    padding_x: f32,
) -> Stateful<Div> {
    let mut button = div()
        .id(id.into())
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .min_h(px(32.0))
        .px(px(padding_x))
        .py(px(6.0))
        .border_1()
        .border_color(tokens.border)
        .rounded(tokens.radius_sm)
        .bg(tokens.bg_input)
        .text_size(px(10.5))
        .line_height(px(12.6))
        .text_color(if danger {
            tokens.error
        } else {
            tokens.text_primary
        });
    if disabled {
        button = button.opacity(tokens.disabled_opacity).cursor_not_allowed();
    } else if danger {
        button = button.cursor_pointer().hover(|style| {
            style
                .border_color(tokens.error)
                .bg(tokens.error_rgb.with_alpha(0.10))
        });
    } else {
        button = button
            .cursor_pointer()
            .hover(|style| style.border_color(tokens.accent).bg(tokens.surface_hover));
    }
    button
}

fn outline_button(
    tokens: &Tokens,
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    padding_x: f32,
    padding_y: f32,
    disabled: bool,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    div()
        .id(id.into())
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .px(px(padding_x))
        .py(px(padding_y))
        .border_1()
        .border_color(tokens.border)
        .rounded(tokens.radius_sm)
        .bg(tokens.bg_card)
        .text_size(px(11.2))
        .line_height(px(13.44))
        .text_color(tokens.text_primary)
        .child(label)
        .when(disabled, |this| this.opacity(0.5).cursor_not_allowed())
        .when(!disabled, |this| {
            this.cursor_pointer()
                .hover(|style| style.border_color(tokens.accent).bg(tokens.surface_hover))
        })
}

fn secondary_small_button(
    tokens: &Tokens,
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    icon_path: Option<&'static str>,
    handler: Rc<dyn Fn(&mut Window, &mut App)>,
) -> AnyElement {
    let label: SharedString = label.into();
    let mut button = div()
        .id(id.into())
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .px(px(10.0))
        .py(px(5.0))
        .border_1()
        .border_color(tokens.border)
        .rounded(tokens.radius_sm)
        .bg(transparent())
        .text_size(px(10.5))
        .line_height(px(12.6))
        .text_color(tokens.text_secondary)
        .cursor_pointer()
        .hover(|style| {
            style
                .border_color(tokens.border_hover)
                .bg(tokens.surface_hover)
                .text_color(tokens.text_primary)
        })
        .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
            cx.stop_propagation();
            handler(window, cx);
        });
    if let Some(path) = icon_path {
        button = button.child(svg_icon(path, 15.0, tokens.text_secondary));
    }
    button.child(label).into_any_element()
}

fn segment_button(
    tokens: &Tokens,
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    icon: Option<AnyElement>,
    active: bool,
    disabled: bool,
    on_click: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
) -> AnyElement {
    let label: SharedString = label.into();
    let mut button = div()
        .id(id.into())
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .min_h(px(28.0))
        .px(px(10.0))
        .py(px(5.0))
        .rounded(tokens.radius_sm)
        .border_1()
        .border_color(if active {
            tokens.border_hover
        } else {
            transparent()
        })
        .bg(if active {
            tokens.surface_selected
        } else {
            transparent()
        })
        .text_size(px(10.5))
        .line_height(px(12.6))
        .text_color(if active {
            tokens.text_primary
        } else {
            tokens.text_secondary
        })
        .whitespace_nowrap()
        .when(active, |this| {
            this.shadow(vec![tokens.shadow_sm.to_box_shadow()])
        });
    if let Some(icon) = icon {
        button = button.child(icon);
    }
    button = button.child(label);
    if disabled {
        button = button.opacity(tokens.disabled_opacity).cursor_default();
    } else {
        button = button.cursor_pointer().hover(move |style| {
            if active {
                style
            } else {
                style
                    .bg(tokens.surface_hover)
                    .text_color(tokens.text_primary)
            }
        });
        if let Some(handler) = on_click {
            button = button.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                handler(window, cx);
            });
        }
    }
    button.into_any_element()
}

fn segmented_control(tokens: &Tokens, children: Vec<AnyElement>) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(2.0))
        .p(px(2.0))
        .border_1()
        .border_color(tokens.border)
        .rounded(tokens.radius)
        .bg(tokens.surface_subtle)
        .children(children)
}

fn progress_bar(tokens: &Tokens, completed: usize, total: usize) -> AnyElement {
    let fraction = if total > 0 {
        (completed as f32 / total as f32).clamp(0.0, 1.0)
    } else {
        0.0
    };
    div()
        .w(px(120.0))
        .h(px(6.0))
        .flex_shrink_0()
        .rounded_full()
        .bg(tokens.surface_active)
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .w(relative(fraction))
                .rounded_full()
                .bg(tokens.accent),
        )
        .into_any_element()
}

fn hint(
    tokens: &Tokens,
    icon_path: Option<&'static str>,
    text: impl Into<SharedString>,
) -> AnyElement {
    let mut el = div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .w_full()
        .px(px(10.0))
        .py(px(8.0))
        .rounded(tokens.radius_sm)
        .bg(tokens.surface_subtle)
        .text_size(px(10.5))
        .line_height(px(15.75))
        .text_color(tokens.text_secondary);
    if let Some(path) = icon_path {
        el = el.child(svg_icon(path, 15.0, tokens.text_secondary));
    }
    el.child(text.into()).into_any_element()
}

fn source_tab(
    tokens: &Tokens,
    source: MarketSource,
    label: &'static str,
    active: bool,
    handler: Rc<dyn Fn(MarketSource, &mut Window, &mut App)>,
) -> AnyElement {
    div()
        .id(SharedString::from(format!(
            "market-tab-{}",
            source.as_str()
        )))
        .flex()
        .items_center()
        .gap(px(7.0))
        .px(px(12.0))
        .py(px(8.0))
        .rounded(tokens.radius_sm)
        .border_1()
        .border_color(if active { tokens.border } else { transparent() })
        .bg(if active {
            tokens.surface_selected
        } else {
            transparent()
        })
        .text_size(px(11.2))
        .line_height(px(13.44))
        .font(tokens.font(tokens.font_weight_medium))
        .text_color(if active {
            tokens.text_primary
        } else {
            tokens.text_secondary
        })
        .cursor_pointer()
        .when(active, |this| {
            this.shadow(vec![BoxShadow {
                color: tokens.accent,
                offset: point(px(0.0), px(-2.0)),
                blur_radius: px(0.0),
                spread_radius: px(0.0),
                inset: true,
            }])
        })
        .when(!active, |this| {
            this.hover(|style| {
                style
                    .bg(tokens.surface_hover)
                    .text_color(tokens.text_primary)
            })
        })
        .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
            cx.stop_propagation();
            handler(source, window, cx);
        })
        .child(source_icon(source, tokens))
        .child(label)
        .into_any_element()
}

fn filter_select_slot(compact: bool, child: impl IntoElement) -> AnyElement {
    div()
        .min_w(px(0.0))
        .when(compact, |this| this.flex_1().min_w(px(140.0)))
        .when(!compact, |this| this.w(px(180.0)))
        .child(child)
        .into_any_element()
}

fn has_active_filters(filters: &MarketFilters) -> bool {
    if filters.source == MarketSource::Local {
        filters.local_source != LocalSourceFilter::All
            || filters.local_sort != LocalSort::NameAsc
            || filters.local_status != LocalStatusFilter::All
    } else {
        filters.category.is_some() || filters.sort != MarketSort::Auto
    }
}

fn filter_panel(
    tokens: &Tokens,
    props: &MarketCatalogProps,
    handlers: &MarketCatalogHandlers,
    compact: bool,
    page_padding: f32,
) -> AnyElement {
    let is_local = props.filters.source == MarketSource::Local;
    let is_mods = props.content_type.is_mods();
    let title = if is_local {
        "Administrar instalados"
    } else {
        "Explorar contenido"
    };

    let compatibility_chip = |label: String| {
        div()
            .px(px(8.0))
            .py(px(3.0))
            .border_1()
            .border_color(tokens.border)
            .rounded(tokens.radius_sm)
            .bg(tokens.surface_selected)
            .text_size(px(10.5))
            .text_color(tokens.text_tertiary)
            .child(label)
    };

    let mut chips = div().flex().items_center().gap(px(6.0)).flex_wrap();
    chips = chips.child(compatibility_chip(format!(
        "Minecraft {}",
        props.filters.game_version
    )));
    if is_mods {
        chips = chips.child(compatibility_chip(props.filters.loader.clone()));
    }

    let heading = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .flex_wrap()
        .w_full()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(svg_icon(
                    "icons/instance/grid.svg",
                    18.0,
                    tokens.text_primary,
                ))
                .child(
                    div()
                        .text_size(px(16.1))
                        .font(tokens.font(tokens.font_weight_bold))
                        .text_color(tokens.text_primary)
                        .child(title),
                ),
        )
        .child(chips);

    let mut search_row = div()
        .flex()
        .items_center()
        .w_full()
        .p(px(4.0))
        .bg(tokens.bg_input)
        .border_1()
        .border_color(tokens.border)
        .rounded(tokens.radius_sm)
        .child(div().flex().items_center().mx(px(12.0)).child(svg_icon(
            "icons/ui/search.svg",
            18.0,
            tokens.text_secondary,
        )))
        .child(div().flex_1().min_w(px(0.0)).child(props.query.clone()));

    if !props.filters.query.is_empty() {
        let clear_query = handlers.on_clear_query.clone();
        search_row = search_row.child(
            div()
                .id("market-clear-search")
                .flex()
                .items_center()
                .justify_center()
                .p(px(8.0))
                .mx(px(6.0))
                .rounded(tokens.radius_sm)
                .cursor_pointer()
                .hover(|style| {
                    style
                        .bg(tokens.surface_hover)
                        .text_color(tokens.text_primary)
                })
                .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                    cx.stop_propagation();
                    clear_query(window, cx);
                })
                .child(svg_icon("icons/ui/close.svg", 16.0, tokens.text_secondary)),
        );
    }

    let search = handlers.on_search.clone();
    search_row = search_row.child(
        div()
            .id("market-search-submit")
            .flex()
            .items_center()
            .justify_center()
            .px(px(if compact { 12.0 } else { 18.0 }))
            .py(px(if compact { 10.0 } else { 8.0 }))
            .rounded(tokens.radius_sm)
            .bg(tokens.accent)
            .text_size(px(11.2))
            .line_height(px(13.44))
            .font(tokens.font(tokens.font_weight_bold))
            .text_color(tokens.accent_text)
            .cursor_pointer()
            .hover(|style| style.bg(tokens.accent_hover))
            .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                search(window, cx);
            })
            .child("Buscar"),
    );

    let tabs = div()
        .flex()
        .items_center()
        .gap(px(4.0))
        .flex_wrap()
        .child(source_tab(
            tokens,
            MarketSource::Modrinth,
            "Modrinth",
            props.filters.source == MarketSource::Modrinth,
            handlers.on_source_change.clone(),
        ))
        .child(source_tab(
            tokens,
            MarketSource::CurseForge,
            "CurseForge",
            props.filters.source == MarketSource::CurseForge,
            handlers.on_source_change.clone(),
        ))
        .child(source_tab(
            tokens,
            MarketSource::Local,
            "Instalados",
            is_local,
            handlers.on_source_change.clone(),
        ));

    let mut filters_row = div()
        .flex()
        .items_end()
        .gap(px(10.0))
        .flex_wrap()
        .when(compact, |this| this.w_full().justify_start())
        .when(!compact, |this| this.flex_1().justify_end())
        .child(filter_select_slot(compact, props.sort_select.clone()));
    if is_local {
        filters_row = filters_row.child(filter_select_slot(
            compact,
            props.local_source_select.clone(),
        ));
    } else if is_mods {
        filters_row = filters_row.child(filter_select_slot(compact, props.category_select.clone()));
    }
    if has_active_filters(props.filters) {
        let clear = handlers.on_clear_filters.clone();
        filters_row = filters_row.child(
            div()
                .id("market-reset-filters")
                .flex()
                .items_center()
                .justify_center()
                .px(px(8.0))
                .py(px(8.0))
                .rounded(tokens.radius_sm)
                .border_1()
                .border_color(tokens.border)
                .bg(transparent())
                .text_size(px(11.2))
                .line_height(px(13.44))
                .text_color(tokens.text_secondary)
                .cursor_pointer()
                .hover(|style| {
                    style
                        .text_color(tokens.text_primary)
                        .border_color(tokens.accent)
                })
                .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                    cx.stop_propagation();
                    clear(window, cx);
                })
                .child("Quitar filtros"),
        );
    }

    let browse_controls = div()
        .flex()
        .items_end()
        .justify_between()
        .gap(px(12.0))
        .flex_wrap()
        .w_full()
        .child(tabs)
        .child(filters_row);

    div()
        .flex()
        .flex_col()
        .gap(px(if compact { 10.0 } else { 12.0 }))
        .pt(px(if compact { 14.0 } else { 20.0 }))
        .px(px(page_padding))
        .pb(px(14.0))
        .w_full()
        .flex_shrink_0()
        .bg(tokens.bg_sidebar)
        .border_b_1()
        .border_color(tokens.border)
        .child(heading)
        .child(search_row)
        .child(browse_controls)
        .into_any_element()
}

fn failure_report(
    tokens: &Tokens,
    id: &'static str,
    failures: &[(String, String)],
    open: bool,
    show_copy: bool,
    handlers: &MarketCatalogHandlers,
) -> AnyElement {
    let toggle = handlers.on_toggle_failures_report.clone();
    let header = div()
        .id(SharedString::from(format!("{id}-toggle")))
        .flex()
        .items_center()
        .gap(px(8.0))
        .px(px(12.0))
        .py(px(10.0))
        .rounded(tokens.radius)
        .cursor_pointer()
        .hover(|style| style.bg(tokens.surface_hover))
        .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
            cx.stop_propagation();
            toggle(window, cx);
        })
        .child(svg_icon(
            if open {
                "icons/ui/chevron-down.svg"
            } else {
                "icons/ui/chevron-right.svg"
            },
            15.0,
            tokens.text_primary,
        ))
        .child(
            div()
                .text_size(px(11.2))
                .line_height(px(13.44))
                .text_color(tokens.text_primary)
                .child(format!("Ver archivos sin completar ({})", failures.len())),
        );

    let mut report = div()
        .flex()
        .flex_col()
        .w_full()
        .border_1()
        .border_color(tokens.border)
        .rounded(tokens.radius)
        .bg(tokens.bg_card)
        .overflow_hidden()
        .child(header);

    if open && !failures.is_empty() {
        let visible = failures.len().min(50);
        let rows = failures
            .iter()
            .take(50)
            .enumerate()
            .map(|(index, (filename, error))| {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .w_full()
                    .px(px(10.0))
                    .py(px(8.0))
                    .when(index + 1 < visible, |this| {
                        this.border_b_1().border_color(tokens.border)
                    })
                    .child(
                        div()
                            .text_size(px(10.5))
                            .line_height(px(15.75))
                            .font(tokens.font(tokens.font_weight_medium))
                            .text_color(tokens.text_primary)
                            .whitespace_normal()
                            .child(filename.clone()),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .line_height(px(15.75))
                            .text_color(tokens.text_secondary)
                            .whitespace_normal()
                            .child(error.clone()),
                    )
                    .into_any_element()
            })
            .collect::<Vec<_>>();
        report = report.child(
            div()
                .id(SharedString::from(format!("{id}-list")))
                .flex()
                .flex_col()
                .w_full()
                .max_h(px(120.0))
                .overflow_y_scroll()
                .mx(px(12.0))
                .mb(px(12.0))
                .border_1()
                .border_color(tokens.border)
                .rounded(tokens.radius_sm)
                .bg(tokens.bg_input)
                .children(rows),
        );
        if show_copy {
            report = report.child(
                div()
                    .mx(px(12.0))
                    .mb(px(12.0))
                    .child(secondary_small_button(
                        tokens,
                        SharedString::from(format!("{id}-copy")),
                        "Copiar informe completo",
                        Some("icons/ui/copy.svg"),
                        handlers.on_copy_failures.clone(),
                    )),
            );
        }
    }

    if failures.len() > 50 {
        report = report.child(
            div()
                .mx(px(12.0))
                .mb(px(12.0))
                .text_size(px(10.5))
                .line_height(px(15.75))
                .text_color(tokens.text_secondary)
                .whitespace_normal()
                .child(format!(
                    "Y {} archivos más. Copia el informe completo para ver todos los detalles.",
                    failures.len() - 50
                )),
        );
    }

    report.into_any_element()
}

fn installed_toolbar(
    tokens: &Tokens,
    props: &MarketCatalogProps,
    handlers: &MarketCatalogHandlers,
    compact: bool,
    narrow: bool,
    page_padding: f32,
) -> AnyElement {
    let is_mods = props.content_type.is_mods();
    let busy = props.local_busy || props.quick_install_busy || props.instance_busy;
    let loading = props.loading;

    let add_disabled = busy || loading;
    let add_handler = handlers.on_add_files.clone();
    let add = primary_toolbar_button(tokens, "market-add-files", add_disabled)
        .when(narrow, |this| this.flex_1())
        .child(svg_icon("icons/ui/upload.svg", 15.0, tokens.accent_text))
        .child("Añadir archivos")
        .when(!add_disabled, move |this| {
            this.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                add_handler(window, cx);
            })
        });

    let open_folder_handler = handlers.on_open_folder.clone();
    let open_folder = toolbar_button(tokens, "market-open-folder", false)
        .when(narrow, |this| this.flex_1())
        .child(svg_icon(
            "icons/instance/folder.svg",
            15.0,
            tokens.text_primary,
        ))
        .child("Abrir carpeta")
        .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
            cx.stop_propagation();
            open_folder_handler(window, cx);
        });

    let mut tools = div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .flex_wrap()
        .w_full()
        .child(add)
        .child(open_folder);

    if is_mods {
        let update_all_disabled = busy || loading || props.updatable_count == 0;
        let update_all_handler = handlers.on_update_all.clone();
        let update_all = toolbar_button(tokens, "market-update-all", update_all_disabled)
            .when(narrow, |this| this.flex_1())
            .child(svg_icon("icons/ui/download.svg", 15.0, tokens.text_primary))
            .child("Actualizar todos")
            .when(!update_all_disabled, move |this| {
                this.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                    cx.stop_propagation();
                    update_all_handler(window, cx);
                })
            });
        tools = tools.child(update_all);
    }

    let refresh_disabled = props.local_busy || loading;
    let refresh_handler = handlers.on_refresh.clone();
    let refresh = toolbar_button(tokens, "market-refresh", refresh_disabled)
        .when(narrow, |this| this.flex_1())
        .child(svg_icon("icons/ui/refresh.svg", 15.0, tokens.text_primary))
        .child("Recargar")
        .when(!refresh_disabled, move |this| {
            this.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                refresh_handler(window, cx);
            })
        });

    let list_handler: Rc<dyn Fn(&mut Window, &mut App)> = {
        let handler = handlers.on_set_view.clone();
        Rc::new(move |window: &mut Window, cx: &mut App| handler(MarketView::List, window, cx))
    };
    let cards_handler: Rc<dyn Fn(&mut Window, &mut App)> = {
        let handler = handlers.on_set_view.clone();
        Rc::new(move |window: &mut Window, cx: &mut App| handler(MarketView::Cards, window, cx))
    };
    let view_options = segmented_control(
        tokens,
        vec![
            segment_button(
                tokens,
                "market-view-list",
                "Lista",
                Some(svg_icon("icons/log/logs.svg", 15.0, tokens.text_secondary)),
                props.view == MarketView::List,
                false,
                Some(list_handler),
            ),
            segment_button(
                tokens,
                "market-view-cards",
                "Tarjetas",
                Some(svg_icon(
                    "icons/instance/grid.svg",
                    15.0,
                    tokens.text_secondary,
                )),
                props.view == MarketView::Cards,
                false,
                Some(cards_handler),
            ),
        ],
    )
    .when(!narrow, |this| this.ml_auto())
    .when(narrow, |this| this.ml(px(0.0)));

    tools = tools.child(refresh).child(view_options);

    let mut selection = div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .flex_wrap()
        .w_full();

    if is_mods && props.has_modpack {
        let buttons = [ModOwnership::Own, ModOwnership::Pack, ModOwnership::All]
            .into_iter()
            .map(|ownership| {
                let handler: Rc<dyn Fn(&mut Window, &mut App)> = {
                    let handler = handlers.on_ownership_change.clone();
                    Rc::new(move |window: &mut Window, cx: &mut App| handler(ownership, window, cx))
                };
                segment_button(
                    tokens,
                    SharedString::from(format!("market-ownership-{}", ownership.label())),
                    ownership.label(),
                    None,
                    props.filters.local_ownership == ownership,
                    props.local_busy,
                    Some(handler),
                )
            })
            .collect::<Vec<_>>();
        selection = selection.child(segmented_control(tokens, buttons));
    }

    if is_mods {
        let statuses = [
            (LocalStatusFilter::All, "Todos", "all"),
            (LocalStatusFilter::Enabled, "Habilitados", "enabled"),
            (LocalStatusFilter::Disabled, "Deshabilitados", "disabled"),
        ];
        let status_buttons = statuses
            .into_iter()
            .map(|(value, label, key)| {
                let handler: Rc<dyn Fn(&mut Window, &mut App)> = {
                    let handler = handlers.on_status_change.clone();
                    Rc::new(move |window: &mut Window, cx: &mut App| handler(value, window, cx))
                };
                segment_button(
                    tokens,
                    SharedString::from(format!("market-status-{key}")),
                    label,
                    None,
                    props.filters.local_status == value,
                    props.local_busy,
                    Some(handler),
                )
            })
            .collect::<Vec<_>>();
        selection = selection.child(segmented_control(tokens, status_buttons));
    }

    let select_all_disabled = busy || loading || props.items.is_empty();
    let select_all_handler = handlers.on_select_all.clone();
    let select_all = toolbar_button(tokens, "market-select-all", select_all_disabled)
        .child(svg_icon(
            "icons/instance/check-square.svg",
            15.0,
            tokens.text_primary,
        ))
        .child("Seleccionar resultados")
        .when(!select_all_disabled, move |this| {
            this.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                select_all_handler(window, cx);
            })
        });

    let clear_selection_disabled = busy || props.checked_files.is_empty();
    let clear_selection_handler = handlers.on_clear_selection.clone();
    let clear_selection =
        toolbar_button(tokens, "market-clear-selection", clear_selection_disabled)
            .child(svg_icon("icons/ui/close.svg", 15.0, tokens.text_primary))
            .child("Limpiar selección")
            .when(!clear_selection_disabled, move |this| {
                this.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                    cx.stop_propagation();
                    clear_selection_handler(window, cx);
                })
            });

    let has_selection = !props.checked_files.is_empty();
    selection = selection.child(select_all).child(clear_selection).child(
        div()
            .px(px(8.0))
            .py(px(5.0))
            .rounded(tokens.radius_sm)
            .text_size(px(10.5))
            .line_height(px(15.75))
            .text_color(if has_selection {
                tokens.text_primary
            } else {
                tokens.text_secondary
            })
            .when(has_selection, |this| this.bg(tokens.surface_selected))
            .when(!narrow, |this| this.ml_auto())
            .when(narrow, |this| this.w_full())
            .child(format!(
                "{} instalados · {} visibles · {} seleccionados",
                props.local_count,
                props.total,
                props.checked_files.len()
            )),
    );

    let mut toolbar = div()
        .id("market-installed-toolbar")
        .flex()
        .flex_col()
        .gap(px(10.0))
        .w_full()
        .flex_shrink_0()
        .max_h(px(280.0))
        .overflow_y_scroll()
        .px(px(if compact { 14.0 } else { page_padding }))
        .py(px(if compact { 10.0 } else { 12.0 }))
        .border_b_1()
        .border_color(tokens.border)
        .bg(tokens.bg_sidebar)
        .text_size(px(11.2))
        .text_color(tokens.text_primary)
        .child(tools)
        .child(selection);

    if has_selection {
        let mut batch = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .flex_wrap()
            .w_full()
            .p(px(8.0))
            .border_1()
            .border_color(tokens.border_hover)
            .rounded(tokens.radius)
            .bg(tokens.surface_subtle);
        if is_mods {
            let enable_handler = {
                let handler = handlers.on_batch_action.clone();
                Rc::new(move |window: &mut Window, cx: &mut App| {
                    handler("enable", window, cx);
                }) as Rc<dyn Fn(&mut Window, &mut App)>
            };
            let disable_handler = {
                let handler = handlers.on_batch_action.clone();
                Rc::new(move |window: &mut Window, cx: &mut App| {
                    handler("disable", window, cx);
                }) as Rc<dyn Fn(&mut Window, &mut App)>
            };
            let enable = toolbar_button(tokens, "market-batch-enable", busy)
                .child(svg_icon("icons/ui/check.svg", 15.0, tokens.text_primary))
                .child("Habilitar selección")
                .when(!busy, move |this| {
                    this.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                        cx.stop_propagation();
                        enable_handler(window, cx);
                    })
                });
            let disable = toolbar_button(tokens, "market-batch-disable", busy)
                .child(svg_icon("icons/ui/close.svg", 15.0, tokens.text_primary))
                .child("Deshabilitar selección")
                .when(!busy, move |this| {
                    this.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                        cx.stop_propagation();
                        disable_handler(window, cx);
                    })
                });
            batch = batch.child(enable).child(disable);
        }
        let delete_handler: Rc<dyn Fn(&mut Window, &mut App)> = {
            let handler = handlers.on_batch_action.clone();
            Rc::new(move |window: &mut Window, cx: &mut App| handler("delete", window, cx))
        };
        let delete = danger_toolbar_button(tokens, "market-batch-delete", busy)
            .when(!narrow, |this| this.ml_auto())
            .child(svg_icon("icons/ui/trash.svg", 15.0, tokens.error))
            .child("Eliminar selección")
            .when(!busy, move |this| {
                this.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                    cx.stop_propagation();
                    delete_handler(window, cx);
                })
            });
        batch = batch.child(delete);
        toolbar = toolbar.child(batch);
    }

    if props.instance_busy {
        toolbar = toolbar.child(div().w_full().child(hint(
            tokens,
            Some("icons/instance/clock.svg"),
            "Cierra Minecraft antes de modificar los archivos instalados.",
        )));
    } else if !is_mods {
        toolbar = toolbar.child(div().w_full().child(hint(
            tokens,
            Some("icons/instance/box.svg"),
            "Estos paquetes están instalados. Su activación se configura dentro de Minecraft.",
        )));
    }

    if let Some(report) = props.update_report {
        let has_errors = !props.mod_update_busy && !report.failures.is_empty();
        let mut status = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .flex_wrap()
            .w_full()
            .px(px(12.0))
            .py(px(10.0))
            .border_1()
            .border_color(if has_errors {
                tokens.error_rgb.with_alpha(0.35)
            } else {
                tokens.border
            })
            .rounded(tokens.radius)
            .bg(tokens.bg_card)
            .text_size(px(11.2))
            .line_height(px(16.8))
            .text_color(if has_errors {
                tokens.error
            } else {
                tokens.text_secondary
            });

        if props.mod_update_busy {
            status = status
                .child(progress_bar(tokens, report.completed, report.total.max(1)))
                .child(format!(
                    "Procesando {} de {} archivos…",
                    report.completed, report.total
                ));
            if let Some(file) = report.current_file.as_ref() {
                let label = match report.phase {
                    Some(UpdatePhase::Updating) => format!("Actualizando {file}"),
                    _ => format!("Buscando versiones de {file}"),
                };
                status = status.child(label);
            }
            status = status.child(secondary_small_button(
                tokens,
                "market-cancel-updates",
                "Cancelar pendientes",
                None,
                handlers.on_cancel_updates.clone(),
            ));
        } else {
            let failed = !report.failures.is_empty();
            status = status
                .child(svg_icon(
                    if failed {
                        "icons/ui/error.svg"
                    } else {
                        "icons/ui/check-circle.svg"
                    },
                    16.0,
                    if failed {
                        tokens.error
                    } else {
                        tokens.text_secondary
                    },
                ))
                .child(format!(
                    "Actualizados: {} · Al día: {} · Omitidos: {} · Fallidos: {}",
                    report.updated,
                    report.current,
                    report.skipped,
                    report.failures.len()
                ));
            if report.cancelled {
                status = status.child("Se cancelaron las actualizaciones pendientes.");
            }
        }
        toolbar = toolbar.child(status);

        if !props.mod_update_busy && report.skipped > 0 {
            toolbar = toolbar.child(
                div().w_full().child(hint(
                    tokens,
                    None,
                    "Se omiten mods del pack, archivos sin proveedor identificado, versiones sin actualización compatible y tareas canceladas. Las dependencias se instalan desde la página del mod.",
                )),
            );
        }
        if !props.mod_update_busy && !report.failures.is_empty() {
            toolbar = toolbar.child(failure_report(
                tokens,
                "market-update-failures",
                &report.failures,
                props.failure_report_open,
                false,
                handlers,
            ));
        }
    }

    if let Some(report) = props.local_report {
        let has_errors = !props.local_busy && !report.failures.is_empty();
        let mut status = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .flex_wrap()
            .w_full()
            .px(px(12.0))
            .py(px(10.0))
            .border_1()
            .border_color(if has_errors {
                tokens.error_rgb.with_alpha(0.35)
            } else {
                tokens.border
            })
            .rounded(tokens.radius)
            .bg(tokens.bg_card)
            .text_size(px(11.2))
            .line_height(px(16.8))
            .text_color(if has_errors {
                tokens.error
            } else {
                tokens.text_secondary
            });

        if props.local_busy {
            status = status
                .child(progress_bar(tokens, report.completed, report.total.max(1)))
                .child(format!(
                    "Procesando {} de {} archivos…",
                    report.completed, report.total
                ));
        } else {
            let failed = !report.failures.is_empty();
            status = status
                .child(svg_icon(
                    if failed {
                        "icons/ui/error.svg"
                    } else {
                        "icons/ui/check-circle.svg"
                    },
                    16.0,
                    if failed {
                        tokens.error
                    } else {
                        tokens.text_secondary
                    },
                ))
                .child(format!(
                    "{} completados · {} sin completar",
                    report.succeeded,
                    report.failures.len()
                ));
        }
        toolbar = toolbar.child(status);

        if !props.local_busy && !report.failures.is_empty() {
            toolbar = toolbar.child(failure_report(
                tokens,
                "market-local-failures",
                &report.failures,
                props.failure_report_open,
                true,
                handlers,
            ));
        }
    }

    toolbar.into_any_element()
}

fn results_bar(
    tokens: &Tokens,
    props: &MarketCatalogProps,
    compact: bool,
    page_padding: f32,
) -> AnyElement {
    let mut bar = div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .min_h(px(40.0))
        .w_full()
        .flex_shrink_0()
        .px(px(if compact { 14.0 } else { page_padding }))
        .text_size(px(10.5))
        .text_color(tokens.text_secondary);
    if props.loading {
        bar = bar
            .child(spinner(tokens.text_secondary))
            .child("Buscando contenido…");
    } else if props.error.is_none() {
        bar = bar.child(format!("{} resultados", props.total));
    }
    bar.into_any_element()
}

fn grid_layout(columns: usize, card_height: f32, cards: Vec<AnyElement>) -> AnyElement {
    let mut rows = Vec::new();
    let mut iter = cards.into_iter();
    loop {
        let mut row_cards: Vec<Option<AnyElement>> =
            iter.by_ref().take(columns).map(Some).collect();
        if row_cards.is_empty() {
            break;
        }
        while row_cards.len() < columns {
            row_cards.push(None);
        }
        let row = div()
            .flex()
            .items_stretch()
            .gap(px(12.0))
            .w_full()
            .children(row_cards.into_iter().map(|card| {
                let mut cell = div().flex_1().min_w(px(0.0)).h(px(card_height));
                if let Some(card) = card {
                    cell = cell.child(card);
                }
                cell.into_any_element()
            }));
        rows.push(row.into_any_element());
    }
    div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .w_full()
        .pt(px(8.0))
        .pb(px(8.0))
        .pr(px(8.0))
        .children(rows)
        .into_any_element()
}

fn skeleton_card(tokens: &Tokens, index: usize) -> AnyElement {
    let card = div()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .w_full()
        .h_full()
        .p(px(14.0))
        .border_1()
        .border_color(tokens.border)
        .rounded(tokens.radius)
        .bg(tokens.bg_card)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(
                    div()
                        .size(px(48.0))
                        .flex_shrink_0()
                        .rounded(tokens.radius_sm)
                        .bg(tokens.surface_active),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .flex_1()
                        .min_w(px(0.0))
                        .child(
                            div()
                                .h(px(13.0))
                                .w(relative(0.80))
                                .rounded(tokens.radius_sm)
                                .bg(tokens.surface_active),
                        )
                        .child(
                            div()
                                .h(px(9.0))
                                .w(relative(0.40))
                                .rounded(tokens.radius_sm)
                                .bg(tokens.surface_active),
                        ),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .flex_1()
                .min_w(px(0.0))
                .child(
                    div()
                        .h(px(9.0))
                        .w_full()
                        .rounded(tokens.radius_sm)
                        .bg(tokens.surface_active),
                )
                .child(
                    div()
                        .h(px(9.0))
                        .w(relative(0.70))
                        .rounded(tokens.radius_sm)
                        .bg(tokens.surface_active),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .pt(px(10.0))
                .border_t_1()
                .border_color(tokens.border)
                .child(
                    div()
                        .h(px(9.0))
                        .w(relative(0.40))
                        .rounded(tokens.radius_sm)
                        .bg(tokens.surface_active),
                )
                .child(
                    div()
                        .w(px(64.0))
                        .h(px(28.0))
                        .rounded(tokens.radius_sm)
                        .bg(tokens.surface_active),
                ),
        );

    card.with_animation(
        ("market-skeleton-pulse", index),
        Animation::new(Duration::from_millis(1100)).repeat(),
        |this, delta| {
            let wave = 1.0 - (2.0 * delta - 1.0).abs();
            this.opacity(0.55 + 0.45 * wave)
        },
    )
    .into_any_element()
}

fn install_button(
    tokens: &Tokens,
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    busy: bool,
    disabled: bool,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    let mut button = div()
        .id(id.into())
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .w_full()
        .flex_shrink_0()
        .px(px(12.0))
        .py(px(5.0))
        .border_1()
        .border_color(tokens.border)
        .rounded(tokens.radius_sm)
        .bg(tokens.bg_input)
        .text_size(px(10.08))
        .line_height(px(12.1))
        .font(tokens.font(tokens.font_weight_bold))
        .text_color(tokens.text_primary)
        .whitespace_nowrap();
    if busy {
        button = button.child(spinner(tokens.text_primary));
    }
    button = button.child(label);
    if busy || disabled {
        button = button.opacity(0.6).cursor_not_allowed();
    } else {
        button = button.cursor_pointer().hover(|style| {
            style
                .bg(tokens.accent)
                .border_color(tokens.accent)
                .text_color(tokens.accent_text)
        });
    }
    button
}

fn installed_badge(tokens: &Tokens) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(4.0))
        .px(px(8.0))
        .py(px(3.0))
        .border_1()
        .border_color(tokens.success_rgb.with_alpha(0.25))
        .rounded(tokens.radius_sm)
        .bg(tokens.success_rgb.with_alpha(0.10))
        .text_size(px(8.68))
        .font(tokens.font(tokens.font_weight_bold))
        .text_color(tokens.success)
        .whitespace_nowrap()
        .child(svg_icon("icons/ui/check.svg", 12.0, tokens.success))
        .child("INSTALADO")
        .into_any_element()
}

fn market_item(
    tokens: &Tokens,
    props: &MarketCatalogProps,
    project: &MarketProject,
    icon_image: Option<Arc<gpui::RenderImage>>,
    handlers: &MarketCatalogHandlers,
) -> AnyElement {
    let selected = props.selected_id == Some(project.id.as_str());
    let install_key = project_install_key(project);
    let installing = props.quick_installing_key == Some(install_key.as_str());
    let install_error = props.quick_errors.get(&install_key).map(String::as_str);
    let install_disabled = props.local_busy || props.quick_install_busy || props.instance_busy;
    let can_install = project.installed.is_none() && props.filters.source != MarketSource::Local;

    let select_handler = handlers.on_select_project.clone();
    let install_card_handler = handlers.on_install.clone();
    let select_id = project.id.clone();
    let install_id = project.id.clone();

    let card_id = SharedString::from(format!("market-item-{}", project.id));
    let mut card = div()
        .id(card_id)
        .flex()
        .flex_col()
        .gap(px(12.0))
        .w_full()
        .h_full()
        .min_w(px(0.0))
        .p(px(14.0))
        .border_1()
        .border_color(if selected {
            tokens.accent
        } else {
            tokens.border
        })
        .rounded(tokens.radius)
        .bg(if selected {
            tokens.surface_selected
        } else {
            tokens.bg_card
        })
        .when(project.disabled, |this| this.opacity(0.5))
        .when(!project.disabled && !selected, |this| {
            this.hover(|style| {
                style
                    .bg(tokens.surface_hover)
                    .border_color(tokens.border_hover)
            })
        })
        .when(!project.disabled && selected, |this| {
            this.hover(|style| {
                style
                    .bg(tokens.surface_selected)
                    .border_color(tokens.accent)
            })
        })
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, move |event, window, cx| {
            cx.stop_propagation();
            if event.click_count >= 2 && can_install && !install_disabled {
                install_card_handler(install_id.clone(), window, cx);
            } else if event.click_count < 2 {
                select_handler(select_id.clone(), window, cx);
            }
        });

    let icon_el = match icon_image {
        Some(image) => img(image)
            .object_fit(ObjectFit::Contain)
            .size_full()
            .when(project.disabled, |this| this.grayscale(true))
            .into_any_element(),
        None => svg_icon("icons/brand/cubic.svg", 30.0, tokens.text_tertiary),
    };
    let icon_box = div()
        .flex()
        .items_center()
        .justify_center()
        .size(px(48.0))
        .flex_shrink_0()
        .border_1()
        .border_color(tokens.border)
        .rounded(tokens.radius_sm)
        .bg(tokens.bg_input)
        .overflow_hidden()
        .child(icon_el);

    let author = if project.author.trim().is_empty() {
        "por Autor desconocido".to_string()
    } else {
        format!("por {}", project.author)
    };
    let header = div()
        .flex()
        .items_start()
        .gap(px(10.0))
        .min_w(px(0.0))
        .child(icon_box)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .flex_1()
                .min_w(px(0.0))
                .child(
                    div()
                        .text_size(px(12.6))
                        .line_height(px(16.4))
                        .font(tokens.font(tokens.font_weight_bold))
                        .text_color(tokens.text_primary)
                        .line_clamp(2)
                        .whitespace_normal()
                        .child(project.title.clone()),
                )
                .child(
                    div()
                        .text_size(px(9.8))
                        .text_color(tokens.text_secondary)
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(author),
                ),
        );

    let description_text = if let Some(error) = install_error {
        error.to_string()
    } else if project.description.trim().is_empty() {
        "Sin descripción disponible".to_string()
    } else {
        project.description.clone()
    };
    let description = div()
        .text_size(px(10.5))
        .line_height(px(15.75))
        .text_color(if install_error.is_some() {
            tokens.error
        } else {
            tokens.text_tertiary
        })
        .line_clamp(2)
        .whitespace_normal()
        .flex_1()
        .min_h(px(0.0))
        .child(description_text);

    let open_area = div()
        .flex()
        .flex_col()
        .gap(px(10.0))
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .child(header)
        .child(description);
    card = card.child(open_area);

    let mut meta = div()
        .flex()
        .items_center()
        .gap(px(10.0))
        .flex_wrap()
        .min_w(px(0.0))
        .child(
            div()
                .text_size(px(9.1))
                .text_color(tokens.text_tertiary)
                .child(source_label(project.source)),
        );
    if project.download_count > 0 {
        meta = meta.child(
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .text_size(px(9.8))
                .text_color(tokens.text_secondary)
                .child(svg_icon(
                    "icons/ui/download.svg",
                    12.0,
                    tokens.text_secondary,
                ))
                .child(format_downloads(project.download_count)),
        );
    }

    let action: Option<AnyElement> =
        if install_error.is_some() && project.source == MarketSource::CurseForge {
            let url = format!(
                "https://www.curseforge.com/minecraft/mc-mods/{}/files",
                project.slug.clone().unwrap_or_else(|| project.id.clone())
            );
            let open_url = handlers.on_open_url.clone();
            Some(
                install_button(
                    tokens,
                    SharedString::from(format!("market-open-cf-{}", project.id)),
                    "Añadir archivos",
                    false,
                    false,
                )
                .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                    cx.stop_propagation();
                    open_url(url.clone(), window, cx);
                })
                .into_any_element(),
            )
        } else if project.installed.is_some() {
            Some(installed_badge(tokens))
        } else if can_install {
            let install_handler = handlers.on_install.clone();
            let id = project.id.clone();
            let label = if installing {
                "Instalando…"
            } else if install_error.is_some() {
                "Reintentar"
            } else {
                "Instalar"
            };
            let disabled = install_disabled;
            let button = install_button(
                tokens,
                SharedString::from(format!("market-install-{}", project.id)),
                label,
                installing,
                disabled,
            )
            .when(!installing && !disabled, move |this| {
                this.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                    cx.stop_propagation();
                    install_handler(id.clone(), window, cx);
                })
            });
            Some(button.into_any_element())
        } else {
            None
        };

    let mut actions = div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(6.0))
        .min_h(px(28.0))
        .flex_shrink_0()
        .pt(px(10.0))
        .border_t_1()
        .border_color(tokens.border)
        .child(meta);
    if let Some(action) = action {
        actions = actions.child(action);
    }
    card.child(actions).into_any_element()
}

struct InstalledItemContext<'a> {
    tokens: &'a Tokens,
    project: &'a MarketProject,
    installed: &'a ModDto,
    icon_image: Option<Arc<gpui::RenderImage>>,
    checked: bool,
    compact: bool,
    narrow: bool,
    busy: bool,
    can_toggle: bool,
    updating: bool,
}

fn installed_item(
    context: InstalledItemContext<'_>,
    handlers: &MarketCatalogHandlers,
) -> AnyElement {
    let InstalledItemContext {
        tokens,
        project,
        installed,
        icon_image,
        checked,
        compact,
        narrow,
        busy,
        can_toggle,
        updating,
    } = context;
    let protected = installed.pack_locked;

    let check_handler = handlers.on_toggle_checked.clone();
    let check_filename = installed.filename.clone();
    let mut checkbox = div()
        .id(SharedString::from(format!(
            "installed-check-{}",
            installed.filename
        )))
        .flex()
        .items_center()
        .justify_center()
        .size(px(18.0))
        .flex_shrink_0()
        .rounded(tokens.radius_sm)
        .border_1()
        .border_color(if checked {
            tokens.accent
        } else {
            tokens.border_hover
        })
        .bg(if checked {
            tokens.accent
        } else {
            tokens.bg_input
        })
        .when(!compact, |this| this.mt(px(4.0)))
        .when(checked, |this| {
            this.child(svg_icon("icons/ui/check.svg", 12.0, tokens.accent_text))
        });
    if busy || protected {
        checkbox = checkbox.opacity(tokens.disabled_opacity).cursor_default();
    } else {
        checkbox = checkbox
            .cursor_pointer()
            .hover(|style| style.border_color(tokens.accent))
            .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                check_handler(check_filename.clone(), window, cx);
            });
    }

    let open_handler = handlers.on_select_project.clone();
    let open_id = project.id.clone();
    let mut open_item = div()
        .id(SharedString::from(format!("installed-open-{}", project.id)))
        .flex()
        .items_center()
        .gap(px(12.0))
        .flex_1()
        .min_w(px(0.0))
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
            cx.stop_propagation();
            open_handler(open_id.clone(), window, cx);
        });

    if !(compact && narrow) {
        let icon_el = match icon_image {
            Some(image) => img(image)
                .object_fit(ObjectFit::Contain)
                .size_full()
                .into_any_element(),
            None => svg_icon("icons/brand/cubic.svg", 24.0, tokens.text_tertiary),
        };
        open_item = open_item.child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(40.0))
                .flex_shrink_0()
                .p(px(4.0))
                .rounded(tokens.radius_sm)
                .bg(tokens.bg_input)
                .child(icon_el),
        );
    }

    let filename_text = if let Some(pack) = installed.pack_name.as_ref() {
        format!("Este mod es provisto por: {pack}")
    } else {
        installed.filename.clone()
    };
    let status_text = if can_toggle {
        if project.disabled {
            "Deshabilitados"
        } else {
            "Habilitados"
        }
    } else {
        "Instalado"
    };
    let muted = can_toggle && project.disabled;

    let info = div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .flex_1()
        .min_w(px(0.0))
        .child(
            div()
                .text_size(px(12.6))
                .font(tokens.font(tokens.font_weight_bold))
                .text_color(tokens.text_primary)
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .child(project.title.clone()),
        )
        .child(
            div()
                .text_size(px(10.5))
                .text_color(tokens.text_secondary)
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .child(filename_text),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .text_size(px(9.8))
                .text_color(tokens.text_secondary)
                .overflow_hidden()
                .whitespace_nowrap()
                .child(
                    div().overflow_hidden().text_ellipsis().child(
                        installed
                            .version
                            .clone()
                            .unwrap_or_else(|| "Sin versión".to_string()),
                    ),
                )
                .child(
                    div()
                        .overflow_hidden()
                        .text_ellipsis()
                        .child(source_label(project.source)),
                )
                .child(
                    div()
                        .px(px(5.0))
                        .py(px(1.0))
                        .border_1()
                        .border_color(if muted {
                            tokens.border
                        } else {
                            tokens.border_hover
                        })
                        .rounded(tokens.radius_sm)
                        .bg(if muted {
                            transparent()
                        } else {
                            tokens.surface_raised
                        })
                        .line_height(px(11.76))
                        .text_color(if muted {
                            tokens.text_muted
                        } else {
                            tokens.text_primary
                        })
                        .child(status_text),
                ),
        );
    open_item = open_item.child(info);

    let padding_x = if compact && narrow { 6.0 } else { 10.0 };
    let mut actions =
        div()
            .flex()
            .items_center()
            .gap(px(if compact && narrow { 4.0 } else { 8.0 }));

    let can_update = can_toggle
        && installed.pack_name.is_none()
        && !protected
        && installed
            .project_id
            .as_deref()
            .is_some_and(|id| !id.is_empty())
        && !installed.sha1.is_empty()
        && matches!(
            installed.source_kind(),
            MarketSource::Modrinth | MarketSource::CurseForge
        );
    if can_update {
        let handler = handlers.on_update_local.clone();
        let filename = installed.filename.clone();
        let disabled = busy || updating;
        let mut button = item_action_button(
            tokens,
            SharedString::from(format!("installed-update-{}", installed.filename)),
            disabled,
            false,
            padding_x,
        );
        if updating {
            button = button.child(spinner(tokens.text_primary));
        } else {
            button = button.child(svg_icon("icons/ui/download.svg", 14.0, tokens.text_primary));
        }
        if !(compact && narrow) {
            button = button.child(if updating {
                "Actualizando…"
            } else {
                "Actualizar"
            });
        }
        if !disabled {
            button = button.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                handler(filename.clone(), window, cx);
            });
        }
        actions = actions.child(button);
    }

    if can_toggle {
        let handler = handlers.on_toggle_local.clone();
        let filename = installed.filename.clone();
        let disabled = busy || protected;
        let mut button = item_action_button(
            tokens,
            SharedString::from(format!("installed-toggle-{}", installed.filename)),
            disabled,
            false,
            padding_x,
        )
        .child(svg_icon(
            if project.disabled {
                "icons/ui/check.svg"
            } else {
                "icons/ui/close.svg"
            },
            14.0,
            tokens.text_primary,
        ))
        .child(if project.disabled {
            "Habilitar"
        } else {
            "Deshabilitar"
        });
        if !disabled {
            button = button.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                handler(filename.clone(), window, cx);
            });
        }
        actions = actions.child(button);
    }

    {
        let handler = handlers.on_delete_local.clone();
        let filename = installed.filename.clone();
        let disabled = busy || protected;
        let mut button = item_action_button(
            tokens,
            SharedString::from(format!("installed-delete-{}", installed.filename)),
            disabled,
            true,
            padding_x,
        )
        .child(svg_icon("icons/ui/trash.svg", 16.0, tokens.error));
        if !disabled {
            button = button.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                handler(filename.clone(), window, cx);
            });
        }
        actions = actions.child(button);
    }

    let mut card = div()
        .id(SharedString::from(format!("installed-card-{}", project.id)))
        .flex()
        .w_full()
        .h_full()
        .min_w(px(0.0))
        .border_1()
        .border_color(if checked {
            tokens.accent
        } else {
            tokens.border
        })
        .rounded(tokens.radius)
        .bg(if checked {
            tokens.surface_selected
        } else {
            tokens.bg_card
        })
        .when(!checked, |this| {
            this.hover(|style| {
                style
                    .bg(tokens.surface_hover)
                    .border_color(tokens.border_hover)
            })
        });

    if compact {
        card = card
            .flex_row()
            .items_center()
            .gap(px(if narrow { 6.0 } else { 10.0 }))
            .px(px(if narrow { 8.0 } else { 12.0 }))
            .py(px(8.0))
            .child(checkbox)
            .child(open_item)
            .child(actions);
    } else {
        card = card
            .flex_col()
            .justify_between()
            .gap(px(10.0))
            .p(px(14.0))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(10.0))
                    .w_full()
                    .min_w(px(0.0))
                    .flex_1()
                    .min_h(px(0.0))
                    .child(checkbox)
                    .child(open_item),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(px(8.0))
                    .w_full()
                    .pt(px(8.0))
                    .border_t_1()
                    .border_color(tokens.border)
                    .child(actions),
            );
    }

    card.into_any_element()
}

fn empty_state(
    tokens: &Tokens,
    props: &MarketCatalogProps,
    handlers: &MarketCatalogHandlers,
) -> AnyElement {
    let is_local = props.filters.source == MarketSource::Local;
    let is_mods = props.content_type.is_mods();

    let empty_block = div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(12.0))
        .px(px(24.0))
        .py(px(32.0))
        .text_center()
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(64.0))
                .border_1()
                .border_color(tokens.border)
                .rounded(tokens.radius)
                .bg(tokens.surface_selected)
                .child(svg_icon(
                    "icons/instance/puzzle.svg",
                    28.0,
                    tokens.text_secondary,
                )),
        )
        .child(
            div()
                .text_size(px(14.7))
                .font(tokens.font(tokens.font_weight_bold))
                .text_color(tokens.text_primary)
                .child(props.empty_title.to_string()),
        )
        .child(
            div()
                .max_w(px(360.0))
                .text_size(px(11.2))
                .line_height(px(17.92))
                .text_color(tokens.text_tertiary)
                .whitespace_normal()
                .text_center()
                .child(props.empty_subtitle.to_string()),
        );

    let mut column = div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .child(empty_block);

    let mut actions: Vec<AnyElement> = Vec::new();
    if is_local
        && is_mods
        && props.has_modpack
        && props.filters.local_ownership != ModOwnership::All
    {
        let handler = handlers.on_ownership_change.clone();
        actions.push(
            outline_button(
                tokens,
                "market-empty-show-all",
                "Mostrar todos los mods",
                14.0,
                8.0,
                false,
            )
            .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                handler(ModOwnership::All, window, cx);
            })
            .into_any_element(),
        );
    }
    if !props.filters.query.is_empty() {
        let handler = handlers.on_clear_query.clone();
        actions.push(
            outline_button(
                tokens,
                "market-empty-clear-search",
                "Limpiar búsqueda",
                14.0,
                8.0,
                false,
            )
            .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                handler(window, cx);
            })
            .into_any_element(),
        );
    }
    let has_filter_action = if is_local {
        props.filters.local_source != LocalSourceFilter::All
            || props.filters.local_status != LocalStatusFilter::All
    } else {
        props.filters.category.is_some()
    };
    if has_filter_action {
        let handler = handlers.on_clear_filters.clone();
        actions.push(
            outline_button(
                tokens,
                "market-empty-clear-filters",
                "Quitar filtros",
                14.0,
                8.0,
                false,
            )
            .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                handler(window, cx);
            })
            .into_any_element(),
        );
    }
    if !actions.is_empty() {
        column = column.child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .gap(px(10.0))
                .flex_wrap()
                .children(actions),
        );
    }

    column.into_any_element()
}

pub fn render_catalog(
    props: MarketCatalogProps<'_>,
    handlers: MarketCatalogHandlers,
) -> AnyElement {
    let tokens = props.tokens;
    let compact = props.available_width < 700.0;
    let narrow = props.available_width < 550.0;
    let page_padding = if compact { 14.0 } else { 24.0 };
    let is_local = props.filters.source == MarketSource::Local;
    let is_mods = props.content_type.is_mods();
    let busy = props.local_busy || props.quick_install_busy || props.instance_busy;

    let grid_width = (props.available_width - 2.0 * page_padding).max(0.0);
    let columns = (((grid_width - 8.0 + 12.0) / (280.0 + 12.0)).floor() as usize).clamp(1, 4);

    let list_view = is_local && props.view == MarketView::List;
    let content: AnyElement = if !props.items.is_empty() {
        let count = props.items.len();
        let measured_viewport = props.viewport_height;
        let viewport = if measured_viewport > 0.5 {
            measured_viewport
        } else {
            600.0
        };
        let total_rows = count.div_ceil(columns.max(1));
        let content_height = if list_view {
            count as f32 * 84.0 + 10.0
        } else {
            total_rows as f32 * 224.0 + 4.0
        };
        let max_scroll = (content_height - viewport).max(0.0);
        let scroll = props.scroll.clamp(0.0, max_scroll);
        let rows: Vec<AnyElement> = if list_view {
            let first = ((scroll / 84.0).floor() as usize).saturating_sub(3);
            let last = ((((scroll + viewport) / 84.0).ceil() as usize) + 4).min(count);
            (first..last)
                .map(|index| {
                    let project = &props.items[index];
                    let y = 8.0 + index as f32 * 84.0 - scroll;
                    let icon_image = project_icon(project, props.icons);
                    let row = if let Some(installed) = project.installed.as_ref() {
                        let checked = props.checked_files.contains(&installed.filename);
                        let updating = props.updating_file == Some(installed.filename.as_str());
                        installed_item(
                            InstalledItemContext {
                                tokens,
                                project,
                                installed,
                                icon_image,
                                checked,
                                compact: true,
                                narrow,
                                busy,
                                can_toggle: is_mods,
                                updating,
                            },
                            &handlers,
                        )
                    } else {
                        market_item(tokens, &props, project, icon_image, &handlers)
                    };
                    div()
                        .absolute()
                        .top(px(y))
                        .left(px(8.0))
                        .right(px(8.0))
                        .h(px(78.0))
                        .child(row)
                        .into_any_element()
                })
                .collect()
        } else {
            let first_row = ((scroll / 224.0).floor() as usize).saturating_sub(2);
            let last_row = ((((scroll + viewport) / 224.0).ceil() as usize) + 3).min(total_rows);
            (first_row..last_row)
                .map(|row| {
                    let y = 8.0 + row as f32 * 224.0 - scroll;
                    let start = row * columns;
                    let end = (start + columns).min(count);
                    let mut cells: Vec<AnyElement> = (start..end)
                        .map(|index| {
                            let project = &props.items[index];
                            let icon_image = project_icon(project, props.icons);
                            let card =
                                if is_local && let Some(installed) = project.installed.as_ref() {
                                    let checked = props.checked_files.contains(&installed.filename);
                                    let updating =
                                        props.updating_file == Some(installed.filename.as_str());
                                    installed_item(
                                        InstalledItemContext {
                                            tokens,
                                            project,
                                            installed,
                                            icon_image,
                                            checked,
                                            compact: false,
                                            narrow,
                                            busy,
                                            can_toggle: is_mods,
                                            updating,
                                        },
                                        &handlers,
                                    )
                                } else {
                                    market_item(tokens, &props, project, icon_image, &handlers)
                                };
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .h(px(212.0))
                                .child(card)
                                .into_any_element()
                        })
                        .collect();
                    while cells.len() < columns {
                        cells.push(
                            div()
                                .flex_1()
                                .min_w(px(0.0))
                                .h(px(212.0))
                                .into_any_element(),
                        );
                    }
                    div()
                        .absolute()
                        .top(px(y))
                        .left(px(0.0))
                        .right(px(8.0))
                        .h(px(212.0))
                        .flex()
                        .items_stretch()
                        .gap(px(12.0))
                        .children(cells)
                        .into_any_element()
                })
                .collect()
        };
        let on_scroll = handlers.on_catalog_scroll.clone();
        let on_measure = handlers.on_catalog_measure.clone();
        let measure = canvas(
            move |bounds, window, cx| {
                let height = f32::from(bounds.size.height);
                if (height - measured_viewport).abs() > 0.5 {
                    on_measure(height, window, cx);
                }
            },
            |_bounds, _state: (), _window: &mut Window, _cx: &mut App| {},
        )
        .absolute()
        .top(px(0.0))
        .left(px(0.0))
        .size_full();
        div()
            .id("market-results-scroll")
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .w_full()
            .overflow_hidden()
            .occlude()
            .on_scroll(move |event: &ScrollEvent, window, cx| {
                let delta = match event.delta {
                    ScrollDelta::Pixels(delta) => f32::from(delta.y),
                    ScrollDelta::Lines(delta) => delta.y * 20.0,
                };
                on_scroll(delta, max_scroll, window, cx);
            })
            .child(measure)
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(content_height))
                    .children(rows),
            )
            .into_any_element()
    } else if props.loading {
        let cards = (0..12)
            .map(|index| skeleton_card(tokens, index))
            .collect::<Vec<_>>();
        let grid = grid_layout(columns, 212.0, cards);
        div()
            .id("market-results-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .w_full()
            .overflow_y_scroll()
            .child(grid)
            .into_any_element()
    } else if props.error.is_none() {
        div()
            .id("market-results-scroll")
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .flex_1()
            .min_h(px(0.0))
            .w_full()
            .overflow_y_scroll()
            .child(empty_state(tokens, &props, &handlers))
            .into_any_element()
    } else {
        div()
            .id("market-results-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.0))
            .w_full()
            .overflow_y_scroll()
            .into_any_element()
    };

    let results_area = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .min_w(px(0.0))
        .ml(px(page_padding))
        .mr(px(page_padding))
        .overflow_hidden()
        .child(content);

    let mut root = div()
        .id("market-catalog-root")
        .flex()
        .flex_col()
        .w_full()
        .h_full()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .bg(tokens.bg_main)
        .overflow_hidden()
        .text_size(tokens.font_size_base)
        .font(tokens.font(tokens.font_weight_normal))
        .text_color(tokens.text_primary)
        .child(filter_panel(
            tokens,
            &props,
            &handlers,
            compact,
            page_padding,
        ));

    if is_local {
        root = root.child(installed_toolbar(
            tokens,
            &props,
            &handlers,
            compact,
            narrow,
            page_padding,
        ));
    }

    root = root
        .child(results_bar(tokens, &props, compact, page_padding))
        .child(results_area);

    if let Some(error) = props.error {
        let retry = handlers.on_retry.clone();
        root = root.child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .flex_wrap()
                .gap(px(10.0))
                .w_full()
                .flex_shrink_0()
                .px(px(page_padding))
                .py(px(10.0))
                .min_h(px(48.0))
                .text_size(px(11.2))
                .text_color(tokens.error)
                .child(
                    div()
                        .id("market-error-text")
                        .min_w(px(0.0))
                        .max_h(px(80.0))
                        .overflow_y_scroll()
                        .whitespace_normal()
                        .child(error.to_string()),
                )
                .child(
                    outline_button(
                        tokens,
                        "market-footer-retry",
                        "Reintentar",
                        16.0,
                        7.0,
                        false,
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        move |_event, window, cx| {
                            cx.stop_propagation();
                            retry(window, cx);
                        },
                    ),
                ),
        );
    } else if !props.items.is_empty() {
        let mut footer = div()
            .flex()
            .items_center()
            .justify_center()
            .flex_wrap()
            .gap(px(10.0))
            .w_full()
            .flex_shrink_0()
            .px(px(page_padding))
            .py(px(10.0))
            .min_h(px(48.0))
            .text_size(px(11.2))
            .text_color(tokens.text_secondary);
        if props.loading_more {
            footer = footer
                .child(spinner(tokens.text_secondary))
                .child("Cargando más resultados…");
        } else if props.has_more {
            let load_more = handlers.on_load_more.clone();
            let disabled = props.loading;
            let button = outline_button(
                tokens,
                "market-load-more",
                "Cargar más",
                16.0,
                7.0,
                disabled,
            )
            .when(!disabled, move |this| {
                this.on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                    cx.stop_propagation();
                    load_more(window, cx);
                })
            });
            footer = footer.child(button);
        } else {
            footer = footer.child("Has visto todos los resultados");
        }
        root = root.child(footer);
    }

    root.with_animation(
        "market-catalog-root-fade",
        Animation::new(Duration::from_millis(150)),
        |this, delta| this.opacity(delta.clamp(0.0, 1.0)),
    )
    .into_any_element()
}
