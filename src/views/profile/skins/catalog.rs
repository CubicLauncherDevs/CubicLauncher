use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::{
    Anchor, AnyElement, App, AppContext, Context, Div, Entity, InteractiveElement, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, ObjectFit, ParentElement, Pixels, Render,
    RenderImage, ScrollDelta, ScrollEvent, SharedString, Size, Stateful,
    StatefulInteractiveElement, Styled, StyledImage, Window, anchored, deferred, div, img, point,
    px,
};

use super::cape_list;
use super::tag_picker::TagPicker;
use super::{spinner, svg_icon};
use crate::callbacks::*;
use crate::components::input::TextInput;
use crate::components::select::{Select, SelectOption};
use crate::components::{Modal, PixelsOrPercent, Tooltip, TooltipPlacement};
use crate::services::mosaicary::{
    self, CATALOG_TAGS_MOST, CatalogFilters, CatalogKind, CatalogPage, CatalogSkin, MOSAICARY_REPO,
};
use crate::services::{i18n, modpack_icons, tasks};
use crate::theme::Tokens;

const PER_ROW_CHOICES: [usize; 4] = [3, 4, 5, 6];

type PickHandler = Callback1<CatalogSkin>;

pub struct SkinCatalogModal {
    tokens: Tokens,
    open: bool,
    on_pick: Option<PickHandler>,
    filters: CatalogFilters,
    search: Entity<TextInput>,
    arms_select: Entity<Select>,
    sort_select: Entity<Select>,
    eyes_select: Entity<Select>,
    category_select: Entity<Select>,
    source_select: Entity<Select>,
    grouped_select: Entity<Select>,
    /// Las capas de la tarjeta abierta, encima de esta lista para no perder el lugar.
    group: Option<Entity<SkinCatalogModal>>,
    per_row_select: Entity<Select>,
    per_row: usize,
    tag_picker: Entity<TagPicker>,
    tags_fetched: bool,
    skins: Vec<CatalogSkin>,
    page: u32,
    pages: u32,
    searching: bool,
    loading_more: bool,
    failed: bool,
    loaded_once: bool,
    generation: u64,
    typing_generation: u64,
    reset_epoch: u64,
    images: HashMap<String, Option<Arc<RenderImage>>>,
    requested: HashSet<String>,
    images_epoch: u64,
    eyes_hint_open: bool,
    eyes_hint_x: Pixels,
    eyes_hint_y: Pixels,
    scroll_accum: f32,
}

impl SkinCatalogModal {
    pub fn new(cx: &mut Context<Self>, tokens: Tokens, kind: CatalogKind) -> Self {
        let weak = cx.weak_entity();
        let search = {
            let weak = weak.clone();
            cx.new(|cx| {
                TextInput::new(
                    cx,
                    tokens,
                    "catalog-search",
                    "Buscar por nombre, etiqueta o jugador",
                    "",
                )
                .on_change(move |value, _window, cx| {
                    let value = value.to_string();
                    weak.update(cx, |view, cx| {
                        view.filters.query = value;
                        view.schedule_search(cx);
                    })
                    .ok();
                })
            })
        };
        let arms_select = {
            let weak = weak.clone();
            cx.new(|cx| {
                Select::new(
                    cx,
                    tokens,
                    "catalog-arms",
                    "any",
                    vec![
                        SelectOption::new("any", "Todos"),
                        SelectOption::new("classic", "Clásico"),
                        SelectOption::new("slim", "Delgado"),
                    ],
                )
                .compact(true)
                .placeholder("Modelo")
                .on_change(move |value, _window, cx| {
                    let value = value.to_string();
                    weak.update(cx, |view, cx| view.set_arms(value, cx)).ok();
                })
            })
        };
        let sort_select = {
            let weak = weak.clone();
            cx.new(|cx| {
                Select::new(
                    cx,
                    tokens,
                    "catalog-sort",
                    mosaicary::default_sort(kind),
                    match kind {
                        CatalogKind::Skins => vec![
                            SelectOption::new("new", "Nuevas"),
                            SelectOption::new("popular", "Populares"),
                            SelectOption::new("downloads", "Descargas"),
                        ],
                        CatalogKind::Capes => vec![
                            SelectOption::new(
                                "quality",
                                i18n::t("userMenu.skinCape.catalog.sortQuality"),
                            ),
                            SelectOption::new("new", i18n::t("userMenu.skinCape.catalog.sortNew")),
                        ],
                    },
                )
                .compact(true)
                .placeholder("Orden")
                .on_change(move |value, _window, cx| {
                    let value = value.to_string();
                    weak.update(cx, |view, cx| view.set_sort(value, cx)).ok();
                })
            })
        };
        let eyes_select = {
            let weak = weak.clone();
            cx.new(|cx| {
                Select::new(
                    cx,
                    tokens,
                    "catalog-eyes",
                    "any",
                    vec![
                        SelectOption::new("any", "Todos"),
                        SelectOption::new("alive", "Vivos"),
                    ],
                )
                .compact(true)
                .placeholder("Ojos")
                .on_change(move |value, _window, cx| {
                    let alive = value == "alive";
                    weak.update(cx, |view, cx| view.set_eyes(alive, cx)).ok();
                })
            })
        };
        let category_select = {
            let weak = weak.clone();
            cx.new(|cx| {
                Select::new(
                    cx,
                    tokens,
                    "catalog-category",
                    "any",
                    vec![
                        SelectOption::new("any", "Todas"),
                        SelectOption::new("girls", "Chicas"),
                        SelectOption::new("boys", "Chicos"),
                        SelectOption::new("characters", "Personajes"),
                        SelectOption::new("creatures", "Criaturas"),
                    ],
                )
                .compact(true)
                .placeholder("Categoría")
                .on_change(move |value, _window, cx| {
                    let value = value.to_string();
                    weak.update(cx, |view, cx| view.set_category(value, cx))
                        .ok();
                })
            })
        };
        let source_select = {
            let weak = weak.clone();
            cx.new(|cx| {
                Select::new(
                    cx,
                    tokens,
                    "catalog-source",
                    "found",
                    vec![
                        SelectOption::new(
                            "found",
                            i18n::t("userMenu.skinCape.catalog.sourceFound"),
                        ),
                        SelectOption::new(
                            "published",
                            i18n::t("userMenu.skinCape.catalog.sourcePublished"),
                        ),
                    ],
                )
                .compact(true)
                .on_change(move |value, _window, cx| {
                    let value = value.to_string();
                    weak.update(cx, |view, cx| view.set_source(value, cx)).ok();
                })
            })
        };
        let grouped_select = {
            let weak = weak.clone();
            cx.new(|cx| {
                Select::new(
                    cx,
                    tokens,
                    "catalog-grouped",
                    "grouped",
                    vec![
                        SelectOption::new(
                            "grouped",
                            i18n::t("userMenu.skinCape.catalog.groupedYes"),
                        ),
                        SelectOption::new("all", i18n::t("userMenu.skinCape.catalog.groupedNo")),
                    ],
                )
                .compact(true)
                .on_change(move |value, _window, cx| {
                    let grouped = value == "grouped";
                    weak.update(cx, |view, cx| view.set_grouped(grouped, cx))
                        .ok();
                })
            })
        };
        let per_row_select = {
            let weak = weak.clone();
            cx.new(|cx| {
                Select::new(
                    cx,
                    tokens,
                    "catalog-per-row",
                    "4",
                    vec![
                        SelectOption::new("3", "3 por fila"),
                        SelectOption::new("4", "4 por fila"),
                        SelectOption::new("5", "5 por fila"),
                        SelectOption::new("6", "6 por fila"),
                    ],
                )
                .compact(true)
                .placeholder("Por fila")
                .on_change(move |value, _window, cx| {
                    let value = value.to_string();
                    weak.update(cx, |view, cx| view.set_per_row(value, cx)).ok();
                })
            })
        };
        let tag_picker = { cx.new(|cx| TagPicker::new(cx, tokens)) };
        {
            let weak_toggle = weak.clone();
            let weak_clear = weak.clone();
            let weak_all = weak.clone();
            tag_picker.update(cx, |picker, _cx| {
                picker.set_handlers(
                    Rc::new(move |tag, _window, cx| {
                        weak_toggle
                            .update(cx, |view, cx| view.toggle_tag(tag, cx))
                            .ok();
                    }),
                    Rc::new(move |_window, cx| {
                        weak_clear.update(cx, |view, cx| view.clear_tags(cx)).ok();
                    }),
                    Rc::new(move |all, _window, cx| {
                        weak_all
                            .update(cx, |view, cx| view.set_tags_all(all, cx))
                            .ok();
                    }),
                );
            });
        }
        Self {
            tokens,
            open: false,
            on_pick: None,
            filters: CatalogFilters::new(kind),
            search,
            arms_select,
            sort_select,
            eyes_select,
            category_select,
            source_select,
            grouped_select,
            group: None,
            per_row_select,
            per_row: 4,
            tag_picker,
            tags_fetched: false,
            skins: Vec::new(),
            page: 0,
            pages: 0,
            searching: false,
            loading_more: false,
            failed: false,
            loaded_once: false,
            generation: 0,
            typing_generation: 0,
            reset_epoch: 0,
            images: HashMap::new(),
            requested: HashSet::new(),
            images_epoch: 0,
            eyes_hint_open: false,
            eyes_hint_x: px(0.0),
            eyes_hint_y: px(0.0),
            scroll_accum: 0.0,
        }
    }

    pub fn set_on_pick(&mut self, handler: PickHandler) {
        self.on_pick = Some(handler);
    }

    pub fn set_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if self.open == open {
            return;
        }
        if open {
            self.open = true;
            if !self.loaded_once {
                self.loaded_once = true;
                self.load(true, cx);
            } else if !self.skins.is_empty() {
                self.fetch_missing_images(cx);
            }
            if !self.tags_fetched && self.filters.kind == CatalogKind::Skins {
                self.fetch_tags(cx);
            }
        } else {
            self.open = false;
            self.group = None;
            self.clear_images();
            self.searching = false;
            self.loading_more = false;
        }
        cx.notify();
    }

    pub fn reset(&mut self, cx: &mut Context<Self>) {
        self.generation = self.generation.wrapping_add(1);
        self.typing_generation = self.typing_generation.wrapping_add(1);
        self.reset_epoch = self.reset_epoch.wrapping_add(1);
        self.open = false;
        self.group = None;
        self.filters = CatalogFilters::new(self.filters.kind);
        self.skins.clear();
        self.page = 0;
        self.pages = 0;
        self.searching = false;
        self.loading_more = false;
        self.failed = false;
        self.loaded_once = false;
        self.tags_fetched = false;
        self.per_row = 4;
        self.eyes_hint_open = false;
        self.scroll_accum = 0.0;
        self.clear_images();
        self.search.update(cx, |input, cx| input.set_value("", cx));
        self.arms_select
            .update(cx, |select, cx| select.set_value("any", cx));
        let sort = self.filters.sort.clone();
        self.sort_select
            .update(cx, |select, cx| select.set_value(sort, cx));
        self.eyes_select
            .update(cx, |select, cx| select.set_value("any", cx));
        self.category_select
            .update(cx, |select, cx| select.set_value("any", cx));
        self.source_select
            .update(cx, |select, cx| select.set_value("found", cx));
        self.grouped_select
            .update(cx, |select, cx| select.set_value("grouped", cx));
        self.per_row_select
            .update(cx, |select, cx| select.set_value("4", cx));
        self.tag_picker.update(cx, |picker, cx| picker.clear(cx));
        cx.notify();
    }

    fn clear_images(&mut self) {
        self.images_epoch = self.images_epoch.wrapping_add(1);
        self.images.clear();
        self.images.shrink_to_fit();
        self.requested.clear();
    }

    fn fetch_tags(&mut self, cx: &mut Context<Self>) {
        if self.tags_fetched {
            return;
        }
        self.tags_fetched = true;
        let token = self.reset_epoch;
        let handle = tasks::spawn(mosaicary::fetch_tags());
        cx.spawn(async move |this, cx| {
            let result = match handle.await {
                Ok(result) => result,
                Err(error) => Err(error.to_string()),
            };
            this.update(cx, |view, cx| {
                if view.reset_epoch != token {
                    return;
                }
                match result {
                    Ok(tags) => {
                        view.tag_picker
                            .update(cx, |picker, cx| picker.set_tags(tags, cx));
                        cx.notify();
                    }
                    Err(_) => {
                        view.tags_fetched = false;
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    fn set_arms(&mut self, value: String, cx: &mut Context<Self>) {
        if self.filters.arms == value {
            return;
        }
        self.filters.arms = value;
        self.search(cx);
    }

    fn set_sort(&mut self, value: String, cx: &mut Context<Self>) {
        if self.filters.sort == value {
            return;
        }
        self.filters.sort = value;
        self.search(cx);
    }

    fn set_eyes(&mut self, eyes: bool, cx: &mut Context<Self>) {
        if self.filters.eyes == eyes {
            return;
        }
        self.filters.eyes = eyes;
        self.search(cx);
    }

    fn set_category(&mut self, value: String, cx: &mut Context<Self>) {
        if self.filters.category == value {
            return;
        }
        self.filters.category = value;
        self.search(cx);
    }

    fn set_source(&mut self, value: String, cx: &mut Context<Self>) {
        if self.filters.source == value {
            return;
        }
        self.filters.source = value;
        self.search(cx);
    }

    fn set_grouped(&mut self, grouped: bool, cx: &mut Context<Self>) {
        if self.filters.grouped == grouped {
            return;
        }
        self.filters.grouped = grouped;
        self.search(cx);
    }

    fn open_group(&mut self, card: &CatalogSkin, cx: &mut Context<Self>) {
        let tokens = self.tokens;
        let weak = cx.weak_entity();
        let filters = CatalogFilters {
            design: Some(card.id.clone()),
            query: String::new(),
            ..self.filters.clone()
        };
        let per_row = self.per_row;
        let group = cx.new(|cx| {
            let mut group = SkinCatalogModal::new(cx, tokens, filters.kind);
            group.filters = filters;
            group.per_row = per_row;
            group.set_on_pick(Rc::new(move |cape, window, cx| {
                weak.update(cx, |view, cx| view.pick(cape, window, cx)).ok();
            }));
            group.set_open(true, cx);
            group
        });
        self.group = Some(group);
        cx.notify();
    }

    fn set_per_row(&mut self, value: String, cx: &mut Context<Self>) {
        let next = value
            .parse::<usize>()
            .ok()
            .filter(|n| PER_ROW_CHOICES.contains(n))
            .unwrap_or(4);
        if self.per_row == next {
            return;
        }
        self.per_row = next;
        self.scroll_accum = 0.0;
        cx.notify();
    }

    fn toggle_tag(&mut self, tag: String, cx: &mut Context<Self>) {
        if let Some(position) = self.filters.tags.iter().position(|one| one == &tag) {
            self.filters.tags.remove(position);
        } else {
            self.filters.tags.push(tag);
            if self.filters.tags.len() > CATALOG_TAGS_MOST {
                let excess = self.filters.tags.len() - CATALOG_TAGS_MOST;
                self.filters.tags.drain(0..excess);
            }
        }
        self.sync_tag_picker(cx);
        self.search(cx);
    }

    fn clear_tags(&mut self, cx: &mut Context<Self>) {
        if self.filters.tags.is_empty() {
            return;
        }
        self.filters.tags.clear();
        self.sync_tag_picker(cx);
        self.search(cx);
    }

    fn set_tags_all(&mut self, all: bool, cx: &mut Context<Self>) {
        if self.filters.tags_all == all {
            return;
        }
        self.filters.tags_all = all;
        self.tag_picker
            .update(cx, |picker, cx| picker.set_all(all, cx));
        if self.filters.tags.len() > 1 {
            self.search(cx);
        }
    }

    fn sync_tag_picker(&mut self, cx: &mut Context<Self>) {
        let chosen = self.filters.tags.clone();
        let all = self.filters.tags_all;
        self.tag_picker.update(cx, |picker, cx| {
            picker.set_chosen(chosen, cx);
            picker.set_all(all, cx);
        });
    }

    fn schedule_search(&mut self, cx: &mut Context<Self>) {
        self.typing_generation = self.typing_generation.wrapping_add(1);
        let token = self.typing_generation;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(350))
                .await;
            this.update(cx, |view, cx| {
                if view.typing_generation == token && view.open {
                    view.search(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn search(&mut self, cx: &mut Context<Self>) {
        self.typing_generation = self.typing_generation.wrapping_add(1);
        self.scroll_accum = 0.0;
        self.load(true, cx);
    }

    fn load(&mut self, reset: bool, cx: &mut Context<Self>) {
        if !reset && (self.searching || self.loading_more) {
            return;
        }
        self.scroll_accum = 0.0;
        let mine = self.generation.wrapping_add(1);
        self.generation = mine;
        let asked = self.filters.clone();
        if reset {
            if let Some(cached) = mosaicary::loaded_for(&asked) {
                self.clear_images();
                self.skins = cached.skins;
                self.page = cached.page;
                self.pages = cached.pages;
                self.searching = false;
                self.loading_more = false;
                self.failed = false;
                if self.open {
                    self.fetch_missing_images(cx);
                }
                cx.notify();
                return;
            }
            self.clear_images();
            self.searching = true;
            self.loading_more = false;
            self.failed = false;
        } else {
            self.loading_more = true;
            self.failed = false;
        }
        let next_page = if reset { 1 } else { self.page.max(1) + 1 };
        cx.notify();
        let asked_for_keep = asked.clone();
        let handle = tasks::spawn(async move { mosaicary::fetch_page(&asked, next_page).await });
        cx.spawn(async move |this, cx| {
            let result = match handle.await {
                Ok(result) => result,
                Err(error) => Err(error.to_string()),
            };
            this.update(cx, |view, cx| {
                if view.generation != mine {
                    return;
                }
                view.searching = false;
                view.loading_more = false;
                view.scroll_accum = 0.0;
                match result {
                    Ok(page_result) => {
                        let CatalogPage { skins, page, pages } = page_result;
                        if reset {
                            view.skins = skins;
                        } else {
                            let known: HashSet<String> =
                                view.skins.iter().map(|skin| skin.id.clone()).collect();
                            for skin in skins {
                                if !known.contains(&skin.id) {
                                    view.skins.push(skin);
                                }
                            }
                        }
                        view.page = page.max(1);
                        view.pages = pages.max(view.page);
                        view.failed = false;
                        mosaicary::keep_loaded(
                            &asked_for_keep,
                            &CatalogPage {
                                skins: view.skins.clone(),
                                page: view.page,
                                pages: view.pages,
                            },
                        );
                        if view.open {
                            view.fetch_missing_images(cx);
                        }
                    }
                    Err(_) => {
                        view.failed = true;
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn fetch_missing_images(&mut self, cx: &mut Context<Self>) {
        if !self.open {
            return;
        }
        let mut targets = Vec::new();
        for skin in &self.skins {
            if skin.picture.is_empty() || self.requested.contains(&skin.id) {
                continue;
            }
            self.requested.insert(skin.id.clone());
            targets.push((skin.id.clone(), skin.picture.clone()));
        }
        if targets.is_empty() {
            return;
        }
        let token = self.images_epoch;
        let kind = self.filters.kind;
        let handle = tasks::spawn(async move {
            futures::future::join_all(targets.into_iter().map(|(id, url)| async move {
                let image = match kind {
                    CatalogKind::Skins => modpack_icons::fetch_image(&url).await,
                    CatalogKind::Capes => cape_list::fetch_cape_thumb(&url).await,
                };
                (id, image)
            }))
            .await
        });
        cx.spawn(async move |this, cx| {
            let results = match handle.await {
                Ok(results) => results,
                Err(_) => return,
            };
            this.update(cx, |view, cx| {
                if view.images_epoch != token || !view.open {
                    return;
                }
                for (id, image) in results {
                    view.images.insert(id, image);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn pick(&mut self, skin: CatalogSkin, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(handler) = self.on_pick.clone() {
            handler(skin, window, cx);
        }
        self.set_open(false, cx);
    }
}

impl Render for SkinCatalogModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.open {
            return div().into_any_element();
        }
        let tokens = self.tokens;
        let capes = self.filters.kind == CatalogKind::Capes;
        let text = |skins: &str, capes_key: &str| -> String {
            i18n::t(&format!(
                "userMenu.skinCape.catalog.{}",
                if capes { capes_key } else { skins }
            ))
        };
        let viewport = window.viewport_size();
        let weak_close = cx.weak_entity();
        let modal = Modal::new("skin-catalog-modal")
            .title(if self.filters.design.is_some() {
                i18n::t("userMenu.skinCape.catalog.groupTitle")
            } else {
                text("title", "capesTitle")
            })
            .width(PixelsOrPercent::Pixels(px(760.0)))
            .scroll_body(true)
            .on_body_scroll(cx.listener(|this, event: &ScrollEvent, _window, cx| {
                let delta = match event.delta {
                    ScrollDelta::Pixels(delta) => f32::from(delta.y),
                    ScrollDelta::Lines(delta) => delta.y * 20.0,
                };
                this.scroll_accum = (this.scroll_accum - delta).max(0.0);
                if this.scroll_accum >= 360.0
                    && this.page < this.pages
                    && !this.searching
                    && !this.loading_more
                    && !this.failed
                {
                    this.load(false, cx);
                }
            }))
            .on_close(move |_window, cx| {
                weak_close
                    .update(cx, |view, cx| view.set_open(false, cx))
                    .ok();
            });
        let link_button =
            |id: &'static str, icon: AnyElement, label: &'static str, url: &'static str| {
                div()
                    .id(id)
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .text_color(tokens.accent)
                    .cursor_pointer()
                    .hover(|style| style.text_color(tokens.accent_hover))
                    .on_mouse_down(MouseButton::Left, move |_event, _window, cx| {
                        cx.stop_propagation();
                        let _ = open::that_detached(url);
                    })
                    .child(icon)
                    .child(label)
            };
        let credit = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(4.0))
            .text_size(px(10.5))
            .text_color(tokens.text_secondary)
            .child(text("by", "capesBy"))
            .child(link_button(
                "catalog-link-site",
                img("icons/brand/mosaicary.png")
                    .size(px(14.0))
                    .object_fit(ObjectFit::Contain)
                    .into_any_element(),
                "mosaicary.com",
                "https://mosaicary.com",
            ))
            .child("·")
            .child(link_button(
                "catalog-link-repo",
                svg_icon("icons/brand/github.svg", 13.0, tokens.accent),
                "GitHub",
                MOSAICARY_REPO,
            ));

        let filter_label = |text: &str| {
            div()
                .text_size(px(9.1))
                .font(tokens.font(tokens.font_weight_bold))
                .text_color(tokens.text_secondary)
                .child(text.to_uppercase())
        };
        let search_group = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .col_span(2)
            .min_w(px(0.0))
            .child(filter_label("Buscar"))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .w_full()
                    .min_w(px(0.0))
                    .child(svg_icon("icons/ui/search.svg", 14.0, tokens.text_muted))
                    .child(div().flex_1().min_w(px(0.0)).child(self.search.clone())),
            );
        let model_group = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .min_w(px(0.0))
            .child(filter_label("Modelo"))
            .child(self.arms_select.clone());
        let order_group = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .min_w(px(0.0))
            .child(filter_label("Orden"))
            .child(self.sort_select.clone());
        let eyes_group = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .min_w(px(0.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(filter_label("Ojos"))
                    .child(
                        div()
                            .id("catalog-eyes-hint")
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(13.0))
                            .border_1()
                            .border_color(tokens.text_secondary)
                            .rounded_full()
                            .text_size(px(7.7))
                            .text_color(tokens.text_secondary)
                            .cursor_pointer()
                            .child("?")
                            .on_mouse_move(cx.listener(
                                |this, event: &MouseMoveEvent, _window, cx| {
                                    if !this.eyes_hint_open {
                                        this.eyes_hint_open = true;
                                        this.eyes_hint_x = event.position.x;
                                        this.eyes_hint_y = event.position.y;
                                        cx.notify();
                                    }
                                },
                            ))
                            .on_hover(cx.listener(|this, hovered: &bool, _window, cx| {
                                if !*hovered && this.eyes_hint_open {
                                    this.eyes_hint_open = false;
                                    cx.notify();
                                }
                            })),
                    ),
            )
            .child(self.eyes_select.clone());
        let category_group = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .min_w(px(0.0))
            .child(filter_label("Categoría"))
            .child(self.category_select.clone());
        let tags_group = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .min_w(px(0.0))
            .child(filter_label("Etiquetas"))
            .child(self.tag_picker.clone());
        let per_row_group = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .min_w(px(0.0))
            .child(filter_label("Por fila"))
            .child(self.per_row_select.clone());
        let source_group = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .min_w(px(0.0))
            .child(filter_label(&i18n::t("userMenu.skinCape.catalog.source")))
            .child(self.source_select.clone());
        let grouped_group = div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .min_w(px(0.0))
            .child(filter_label(&i18n::t("userMenu.skinCape.catalog.grouped")))
            .child(self.grouped_select.clone());
        let filter_bar = div()
            .grid()
            .grid_cols(4)
            .items_end()
            .gap(px(10.0))
            .w_full()
            .min_w(px(0.0))
            .child(search_group)
            .when(capes, |this| this.child(source_group))
            .when(!capes, |this| this.child(model_group))
            .child(order_group)
            .when(!capes, |this| {
                this.child(eyes_group)
                    .child(category_group)
                    .child(tags_group)
            })
            .when(capes, |this| this.child(grouped_group))
            .child(per_row_group);

        let has_more = self.page < self.pages;
        let more_failed = self.failed && !self.skins.is_empty();
        let mut body = div()
            .id("catalog-scroll")
            .flex()
            .flex_col()
            .gap(px(12.0))
            .w_full()
            .min_w(px(0.0))
            .when(self.filters.design.is_none(), |this| {
                this.child(credit).child(filter_bar)
            });

        if self.searching && self.skins.is_empty() {
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .w_full()
                    .py(px(32.0))
                    .child(spinner(tokens.text_secondary, 22.0)),
            );
        } else if self.failed && self.skins.is_empty() {
            let retry = div()
                .id("catalog-retry")
                .px(px(12.0))
                .py(px(6.0))
                .border_1()
                .border_color(tokens.border)
                .rounded(tokens.radius_sm)
                .bg(tokens.bg_card)
                .text_size(px(11.2))
                .text_color(tokens.text_primary)
                .cursor_pointer()
                .hover(|style| style.bg(tokens.surface_hover).border_color(tokens.accent))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _event: &MouseDownEvent, _window, cx| {
                        cx.stop_propagation();
                        this.search(cx);
                    }),
                )
                .child("Reintentar");
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(10.0))
                    .w_full()
                    .py(px(32.0))
                    .text_size(px(11.2))
                    .text_color(tokens.text_muted)
                    .child("No se pudo cargar el catálogo.")
                    .child(retry),
            );
        } else if self.skins.is_empty() {
            body = body.child(
                div()
                    .w_full()
                    .py(px(32.0))
                    .text_center()
                    .text_size(px(11.2))
                    .text_color(tokens.text_muted)
                    .child(text("empty", "capesEmpty")),
            );
        } else {
            let columns = self.per_row.max(1) as u16;
            let cards: Vec<AnyElement> = self
                .skins
                .iter()
                .map(|skin| {
                    let group = skin.variants > 1;
                    let note = skin.credit.as_ref().filter(|_| !group).map(|credit| {
                        if skin.worn {
                            format!("La usa {credit}")
                        } else {
                            credit.clone()
                        }
                    });
                    let note = if group {
                        Some(
                            i18n::t("userMenu.skinCape.catalog.variants")
                                .replace("{count}", &skin.variants.to_string()),
                        )
                    } else {
                        note
                    };
                    let entity = cx.entity();
                    let picked = skin.clone();
                    let on_pick: Callback = Rc::new(move |window, cx| {
                        entity.update(cx, |view, cx| {
                            if group {
                                view.open_group(&picked, cx);
                            } else {
                                view.pick(picked.clone(), window, cx);
                            }
                        });
                    });
                    let page_url = skin.page.clone();
                    let page_button = div()
                        .id(SharedString::from(format!("catalog-page-{}", skin.id)))
                        .absolute()
                        .top(px(6.0))
                        .right(px(6.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(22.0))
                        .bg(tokens.bg_overlay)
                        .border_1()
                        .border_color(tokens.border)
                        .rounded(tokens.radius_sm)
                        .text_color(tokens.text_primary)
                        .cursor_pointer()
                        .opacity(0.0)
                        .group_hover(card_group(&skin.id), |style| style.opacity(1.0))
                        .hover(|style| style.bg(tokens.surface_hover))
                        .on_mouse_down(MouseButton::Left, move |_event, _window, cx| {
                            cx.stop_propagation();
                            let _ = open::that_detached(&page_url);
                        })
                        .child(svg_icon(
                            "icons/instance/external-link.svg",
                            12.0,
                            tokens.text_primary,
                        ));
                    catalog_card(
                        &tokens,
                        &skin.id,
                        self.images.get(&skin.id),
                        &skin.name,
                        note,
                        false,
                        on_pick,
                    )
                    .child(page_button)
                    .when(group, |this| {
                        this.child(group_badge(&tokens, skin.variants))
                    })
                    .into_any_element()
                })
                .collect();
            let grid = div()
                .grid()
                .grid_cols(columns)
                .gap(px(10.0))
                .w_full()
                .min_w(px(0.0))
                .when(self.searching, |this| this.opacity(0.5))
                .children(cards);
            body = body.child(grid);
            if more_failed {
                let retry = div()
                    .id("catalog-more-retry")
                    .text_color(tokens.accent)
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _event: &MouseDownEvent, _window, cx| {
                            cx.stop_propagation();
                            this.load(false, cx);
                        }),
                    )
                    .child("Reintentar");
                body = body.child(
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(6.0))
                        .w_full()
                        .pt(px(4.0))
                        .text_size(px(10.5))
                        .text_color(tokens.text_muted)
                        .child(text("moreFailed", "capesMoreFailed"))
                        .child(retry),
                );
            } else if has_more {
                let more = div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .min_h(px(24.0))
                    .pt(px(4.0))
                    .w_full()
                    .when(self.loading_more, |this| {
                        this.child(spinner(tokens.accent, 16.0))
                    });
                body = body.child(more);
            }
        }

        let overlay = modal.render(&tokens, body, None, None);
        let app: &App = cx;
        let tooltip = Tooltip::new(
            "catalog-eyes-tooltip",
            "Se mueven y parpadean con el paquete de recursos Fresh Moves",
        )
        .open(self.eyes_hint_open)
        .at(self.eyes_hint_x, self.eyes_hint_y)
        .placement(TooltipPlacement::Bottom)
        .render(&tokens, window, app);
        div()
            .child(over_window(viewport, overlay))
            .child(tooltip)
            .children(self.group.clone())
            .into_any_element()
    }
}

fn card_group(id: &str) -> SharedString {
    SharedString::from(format!("catalog-card-{id}"))
}

/// Tarjeta de los catálogos: imagen (`None` mientras carga, `Some(None)` si falló), nombre y nota.
pub(super) fn catalog_card(
    tokens: &Tokens,
    id: &str,
    image: Option<&Option<Arc<RenderImage>>>,
    name: &str,
    note: Option<String>,
    selected: bool,
    on_pick: Callback,
) -> Stateful<Div> {
    let picture: AnyElement = match image {
        Some(Some(image)) => img(image.clone())
            .size_full()
            .object_fit(ObjectFit::Contain)
            .into_any_element(),
        Some(None) => svg_icon("icons/instance/image.svg", 22.0, tokens.text_muted),
        None => spinner(tokens.text_muted, 16.0),
    };
    let line = |size: f32, color, text: String| {
        div()
            .w_full()
            .min_w(px(0.0))
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_center()
            .text_size(px(size))
            .text_color(color)
            .child(text)
    };
    let pick = div()
        .id(SharedString::from(format!("catalog-pick-{id}")))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(2.0))
        .w_full()
        .min_w(px(0.0))
        .px(px(8.0))
        .pt(px(6.0))
        .pb(px(8.0))
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
            cx.stop_propagation();
            on_pick(window, cx);
        })
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .w_full()
                .max_w(px(160.0))
                .aspect_square()
                .child(picture),
        )
        .child(
            line(10.08, tokens.text_primary, name.to_string())
                .font(tokens.font(tokens.font_weight_medium)),
        )
        .children(note.map(|note| line(9.1, tokens.text_muted, note)));
    div()
        .id(card_group(id))
        .group(card_group(id))
        .flex()
        .flex_col()
        .relative()
        .min_w(px(0.0))
        .bg(tokens.bg_card)
        .border_1()
        .border_color(if selected {
            tokens.accent
        } else {
            tokens.border
        })
        .rounded(tokens.radius_sm)
        .hover(|style| style.border_color(tokens.accent))
        .child(pick)
}

fn group_badge(tokens: &Tokens, count: u32) -> Div {
    div()
        .absolute()
        .top(px(6.0))
        .left(px(6.0))
        .flex()
        .items_center()
        .gap(px(4.0))
        .h(px(22.0))
        .px(px(6.0))
        .bg(tokens.bg_overlay)
        .border_1()
        .border_color(tokens.border)
        .rounded(tokens.radius_sm)
        .text_size(px(9.1))
        .font(tokens.font(tokens.font_weight_bold))
        .text_color(tokens.text_primary)
        .child(svg_icon("icons/ui/layers.svg", 12.0, tokens.text_primary))
        .child(count.to_string())
}

/// Coloca un modal por encima de toda la ventana, fuera del panel que lo abre.
pub(super) fn over_window(viewport: Size<Pixels>, overlay: impl IntoElement) -> impl IntoElement {
    deferred(
        anchored()
            .anchor(Anchor::TopLeft)
            .position(point(px(0.0), px(0.0)))
            .snap_to_window()
            .child(div().w(viewport.width).h(viewport.height).child(overlay)),
    )
    .with_priority(400)
}
