use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnimationExt, AnyElement, ClipboardItem, Entity, FontWeight, Hsla, InteractiveElement,
    IntoElement, MouseButton, ObjectFit, ParentElement, RenderImage, SharedString,
    StatefulInteractiveElement, Styled, StyledImage, TimedTransformation, Transformation, div, img,
    px, svg,
};

use crate::callbacks::*;
use crate::components::markdown::render_markdown_with_media;
use crate::components::select::Select;
use crate::services::i18n;
use crate::services::market_types::{
    ContentType, MARKET_CATEGORIES, MarketProject, MarketProjectFull, MarketSource, MarketVersion,
    category_label,
};
use crate::theme::Tokens;

pub struct MarketDetailProps<'a> {
    pub tokens: &'a Tokens,
    pub project: &'a MarketProject,
    pub content_type: ContentType,
    pub loader: &'a str,
    pub game_version: &'a str,
    pub full_project: Option<&'a MarketProjectFull>,
    pub readme_markdown: Option<&'a str>,
    pub readme_base_url: Option<&'a str>,
    pub readme_images: &'a HashMap<String, Arc<RenderImage>>,
    pub readme_image_errors: &'a HashSet<String>,
    pub versions: &'a [MarketVersion],
    pub selected_version: Option<&'a MarketVersion>,
    pub version_select: &'a Entity<Select>,
    pub versions_loading: bool,
    pub detail_error: Option<&'a str>,
    pub installing: bool,
    pub action_error: Option<&'a str>,
    pub local_action_error: Option<&'a str>,
    pub local_actions_disabled: bool,
    pub icon_image: Option<Arc<RenderImage>>,
    pub available_width: f32,
    /// Text of the last clipboard copy attempt (success or failure), empty when idle.
    pub copied_label: Option<&'a str>,
    pub copy_failed: bool,
}

pub struct MarketDetailHandlers {
    pub on_close: Callback,
    pub on_refresh_versions: Callback,
    pub on_install: Callback,
    pub on_update_latest: Callback,
    pub on_uninstall: Callback,
    pub on_toggle_enabled: Callback,
    pub on_open_url: Callback1<String>,
    /// Receives the value to copy. When absent, the value is copied straight to the clipboard.
    pub on_copy_value: Option<Callback1<String>>,
}

#[derive(Clone, Copy)]
enum DetailButtonKind {
    Primary,
    Secondary,
    Danger,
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

fn detail_button(
    tokens: &Tokens,
    id: impl Into<SharedString>,
    kind: DetailButtonKind,
    disabled: bool,
    handler: Callback,
) -> gpui::Stateful<gpui::Div> {
    let id: SharedString = id.into();
    let base = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .px(px(12.0))
        .py(px(8.0))
        .rounded(tokens.radius_sm)
        .text_size(px(10.92))
        .font(tokens.font(tokens.font_weight_bold));
    let styled = match kind {
        DetailButtonKind::Primary => base
            .bg(tokens.accent)
            .text_color(tokens.accent_text)
            .when(!disabled, |this| {
                this.hover(|style| style.bg(tokens.accent_hover))
            }),
        DetailButtonKind::Secondary => base
            .bg(tokens.bg_input)
            .text_color(tokens.text_primary)
            .border_1()
            .border_color(tokens.border)
            .when(!disabled, |this| {
                this.hover(|style| style.bg(tokens.surface_hover))
            }),
        DetailButtonKind::Danger => base
            .bg(tokens.error_rgb.with_alpha(0.12))
            .text_color(tokens.error)
            .border_1()
            .border_color(tokens.error_rgb.with_alpha(0.30))
            .when(!disabled, |this| {
                this.hover(|style| style.bg(tokens.error_rgb.with_alpha(0.20)))
            }),
    };
    if disabled {
        styled.opacity(tokens.disabled_opacity).cursor_default()
    } else {
        styled
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                handler(window, cx);
            })
    }
}

fn installed_label(tokens: &Tokens, text: impl Into<SharedString>) -> gpui::Div {
    let text: SharedString = text.into();
    div()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .px(px(12.0))
        .py(px(8.0))
        .text_size(px(10.92))
        .font(tokens.font(tokens.font_weight_bold))
        .text_color(tokens.success)
        .bg(tokens.success_rgb.with_alpha(0.08))
        .border_1()
        .border_color(tokens.success_rgb.with_alpha(0.25))
        .rounded(tokens.radius_sm)
        .child(text)
}

fn version_hint(tokens: &Tokens, text: impl Into<SharedString>) -> gpui::Div {
    let text: SharedString = text.into();
    div()
        .my(px(4.0))
        .text_size(px(10.5))
        .line_height(px(15.75))
        .text_color(tokens.text_secondary)
        .child(text)
}

fn action_error(tokens: &Tokens, text: &str) -> gpui::Div {
    div()
        .w_full()
        .text_size(px(10.5))
        .line_height(px(15.75))
        .text_color(tokens.error)
        .text_align(gpui::TextAlign::Center)
        .whitespace_normal()
        .child(text.to_string())
}

fn format_number(value: u64) -> String {
    if value >= 1_000_000 {
        format!("{:.1}M", value as f64 / 1_000_000.0)
    } else if value >= 1_000 {
        format!("{:.1}K", value as f64 / 1_000.0)
    } else {
        value.to_string()
    }
}

fn capitalize_words(value: &str) -> String {
    value
        .split(' ')
        .map(|word| {
            let mut chars = word.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn section_title(tokens: &Tokens, text: impl Into<SharedString>) -> gpui::Div {
    let text: SharedString = text.into();
    div()
        .text_size(px(10.08))
        .font(tokens.font(tokens.font_weight_bold))
        .text_color(tokens.text_secondary)
        .child(text)
}

fn sidebar_icon(tokens: &Tokens, size: f32) -> AnyElement {
    svg()
        .path("icons/brand/cubic.svg")
        .size(px(size))
        .text_color(tokens.text_muted)
        .into_any_element()
}

fn render_hero(tokens: &Tokens, props: &MarketDetailProps, compact: bool) -> AnyElement {
    let icon_size = if compact { 60.0 } else { 80.0 };
    let icon = props
        .icon_image
        .clone()
        .or_else(|| props.project.icon_image.clone())
        .or_else(|| {
            props
                .project
                .installed
                .as_ref()
                .and_then(|installed| installed.icon_image.clone())
        });

    let mut icon_box = div()
        .flex()
        .items_center()
        .justify_center()
        .size(px(icon_size))
        .flex_shrink_0()
        .overflow_hidden()
        .rounded(tokens.radius_sm)
        .bg(tokens.bg_input)
        .border_1()
        .border_color(tokens.border);
    if let Some(image) = icon {
        icon_box = icon_box.child(img(image).size_full().object_fit(ObjectFit::Contain));
    } else {
        icon_box = icon_box.child(sidebar_icon(tokens, icon_size - 12.0));
    }

    let mut identity = div().flex().flex_col().gap(px(8.0)).min_w(px(0.0));
    identity = identity.child(
        div()
            .text_size(px(if compact { 16.8 } else { 21.0 }))
            .font(tokens.font(tokens.font_weight_bold))
            .text_color(tokens.text_primary)
            .whitespace_normal()
            .child(props.project.title.clone()),
    );

    if let Some(installed) = props.project.installed.as_ref()
        && let Some(pack) = installed.pack_name.as_ref()
    {
        identity = identity.child(
            div()
                .text_size(px(11.2))
                .text_color(tokens.text_secondary)
                .whitespace_normal()
                .child(format!("Este mod es provisto por: {pack}")),
        );
        if installed.pack_modified {
            identity = identity.child(
                div()
                    .text_size(px(11.2))
                    .text_color(tokens.text_secondary)
                    .whitespace_normal()
                    .child("Modificado respecto al pack publicado"),
            );
        }
        if installed.pack_locked {
            identity = identity.child(
                div()
                    .text_size(px(11.2))
                    .text_color(tokens.text_secondary)
                    .whitespace_normal()
                    .child("Este mod está protegido. Desbloquea el pack para modificarlo."),
            );
        }
    }

    let author = if props.project.author.trim().is_empty() {
        i18n::t("market.detail.unknownAuthor")
    } else {
        props.project.author.clone()
    };
    identity = identity.child(
        div()
            .text_size(px(11.9))
            .text_color(tokens.text_secondary)
            .whitespace_normal()
            .child(i18n::t_params(
                "market.item.byAuthor",
                &[("author", &author)],
            )),
    );

    div()
        .flex()
        .items_center()
        .gap(px(18.0))
        .min_w(px(0.0))
        .child(icon_box)
        .child(identity)
        .into_any_element()
}

fn render_content(tokens: &Tokens, props: &MarketDetailProps) -> AnyElement {
    let mut content = div()
        .flex()
        .flex_col()
        .gap(px(20.0))
        .min_w(px(0.0))
        .w_full();

    if !props.project.description.trim().is_empty() {
        content = content.child(
            div()
                .text_size(px(11.9))
                .line_height(px(18.45))
                .text_color(tokens.text_secondary)
                .whitespace_normal()
                .child(props.project.description.clone()),
        );
    }

    if let Some(markdown) = props.readme_markdown.filter(|body| !body.trim().is_empty()) {
        let compact = props.available_width < 700.0;
        let max_image_width = if compact {
            (props.available_width - 28.0).max(120.0)
        } else {
            (props.available_width - 342.0).max(160.0)
        };
        content = content.child(
            div()
                .flex()
                .flex_col()
                .gap(px(16.0))
                .w_full()
                .min_w(px(0.0))
                .pt(px(20.0))
                .border_t_1()
                .border_color(tokens.border)
                .child(section_title(
                    tokens,
                    i18n::t("market.detail.readme").to_uppercase(),
                ))
                .child(render_markdown_with_media(
                    tokens,
                    markdown,
                    props.readme_images,
                    Some(props.readme_image_errors),
                    props.readme_base_url,
                    max_image_width,
                )),
        );
    } else if props.versions_loading {
        let skeleton_color = tokens.text_secondary.opacity(0.16);
        let mut skeleton = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .w_full()
            .pt(px(20.0))
            .border_t_1()
            .border_color(tokens.border)
            .child(
                div()
                    .w(gpui::relative(0.32))
                    .h(px(14.0))
                    .rounded(tokens.radius_sm)
                    .bg(skeleton_color),
            );
        for width in [0.92_f32, 0.86, 0.96, 0.74, 0.88, 0.60] {
            skeleton = skeleton.child(
                div()
                    .w(gpui::relative(width))
                    .h(px(10.0))
                    .rounded(tokens.radius_sm)
                    .bg(skeleton_color),
            );
        }
        content = content.child(skeleton.with_animation(
            "market-detail-readme-skeleton",
            gpui::Animation::new(Duration::from_millis(1700)).repeat(),
            |this, delta| {
                let wave = 1.0 - (2.0 * delta - 1.0).abs();
                this.opacity(0.70 + 0.30 * wave)
            },
        ));
    }

    content.into_any_element()
}

struct LinkRow {
    label: String,
    icon: &'static str,
    url: String,
}

fn source_icon(tokens: &Tokens, source: MarketSource, size: f32) -> AnyElement {
    match source {
        MarketSource::Modrinth => img("images/instances/modth.png")
            .size(px(size))
            .object_fit(ObjectFit::Contain)
            .into_any_element(),
        MarketSource::CurseForge => img("images/instances/curseforge.png")
            .size(px(size))
            .object_fit(ObjectFit::Contain)
            .into_any_element(),
        MarketSource::Local => svg()
            .path("icons/instance/folder.svg")
            .size(px(size.min(24.0)))
            .text_color(tokens.text_secondary)
            .into_any_element(),
    }
}

fn loader_icon(tokens: &Tokens, loader: &str) -> AnyElement {
    let path = match loader {
        "fabric" => Some("images/instances/fabric.png"),
        "forge" => Some("images/instances/forge.png"),
        "neoforge" => Some("images/instances/neoforged.png"),
        "quilt" => Some("images/instances/quilt.png"),
        "optifine" => Some("images/instances/optifine.png"),
        "minecraft" | "vanilla" => Some("images/instances/vanilla.png"),
        _ => None,
    };
    match path {
        Some(path) => img(path)
            .size(px(28.0))
            .object_fit(ObjectFit::Contain)
            .into_any_element(),
        None => svg()
            .path("icons/instance/puzzle.svg")
            .size(px(28.0))
            .text_color(tokens.text_secondary)
            .into_any_element(),
    }
}

fn loader_name(loader: &str) -> String {
    match loader {
        "fabric" => "Fabric".to_string(),
        "forge" => "Forge".to_string(),
        "neoforge" => "NeoForge".to_string(),
        "quilt" => "Quilt".to_string(),
        "optifine" => "OptiFine".to_string(),
        "iris" => "Iris".to_string(),
        "minecraft" => "Minecraft".to_string(),
        _ => loader.to_string(),
    }
}

fn side_label(value: Option<&str>) -> String {
    match value.map(str::trim) {
        None | Some("") => "No especificado".to_string(),
        Some("required") => "Requerido".to_string(),
        Some("optional") => "Opcional".to_string(),
        Some("unsupported") => "No soportado".to_string(),
        Some("unknown") => "Desconocido".to_string(),
        Some(other) => other.to_string(),
    }
}

fn info_section(tokens: &Tokens, title: &'static str, is_last: bool) -> gpui::Div {
    div()
        .flex()
        .flex_col()
        .w_full()
        .min_w(px(0.0))
        .pt(px(16.0))
        .pb(if is_last { px(0.0) } else { px(16.0) })
        .border_t_1()
        .border_color(tokens.border)
        .child(
            div()
                .mb(px(12.0))
                .text_size(px(11.2))
                .font(tokens.font(FontWeight(500.0)))
                .text_color(tokens.text_secondary)
                .child(title),
        )
}

fn technical_card(
    tokens: &Tokens,
    label: &str,
    icon: &'static str,
    body: AnyElement,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .min_w(px(0.0))
        .p(px(8.0))
        .rounded(tokens.radius_sm)
        .bg(tokens.bg_input)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .mb(px(5.0))
                .text_size(px(8.4))
                .font(tokens.font(tokens.font_weight_medium))
                .text_color(tokens.text_secondary)
                .child(
                    svg()
                        .path(icon)
                        .size(px(14.0))
                        .text_color(tokens.text_secondary),
                )
                .child(label.to_uppercase()),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .min_w(px(0.0))
                .text_size(px(10.92))
                .text_color(tokens.text_primary)
                .child(body),
        )
        .into_any_element()
}

fn value_text(tokens: &Tokens, text: String) -> AnyElement {
    div()
        .min_w(px(0.0))
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .text_color(tokens.text_primary)
        .child(text)
        .into_any_element()
}

fn copy_button(
    tokens: &Tokens,
    id: impl Into<SharedString>,
    value: String,
    copied: bool,
    handler: Option<Callback1<String>>,
) -> AnyElement {
    let id: SharedString = id.into();
    let click_value = value.clone();
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(6.0))
        .flex_shrink_0()
        .max_w(gpui::relative(0.68))
        .px(px(8.0))
        .py(px(4.0))
        .border_1()
        .border_color(tokens.border)
        .rounded(tokens.radius_pill)
        .text_size(px(9.1))
        .font(tokens.font(tokens.font_weight_normal))
        .text_color(tokens.text_primary)
        .cursor_pointer()
        .hover(|style| style.bg(tokens.surface_hover).border_color(tokens.accent))
        .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
            cx.stop_propagation();
            if let Some(handler) = handler.as_ref() {
                handler(click_value.clone(), window, cx);
            } else {
                cx.write_to_clipboard(ClipboardItem::new_string(click_value.clone()));
            }
        })
        .child(
            div()
                .min_w(px(0.0))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(value),
        )
        .child(
            svg()
                .path(if copied {
                    "icons/ui/check.svg"
                } else {
                    "icons/ui/copy.svg"
                })
                .size(px(12.0))
                .text_color(tokens.text_primary),
        )
        .into_any_element()
}

fn render_project_info(
    tokens: &Tokens,
    props: &MarketDetailProps,
    handlers: &MarketDetailHandlers,
    copied: bool,
) -> AnyElement {
    let project = props.project;
    let full = props.full_project;
    let source = project.source;
    let source_name = source.label();

    let slug = full
        .and_then(|value| value.slug.as_deref())
        .filter(|value| !value.is_empty())
        .or_else(|| project.slug.as_deref().filter(|value| !value.is_empty()));
    let project_url = match source {
        MarketSource::CurseForge => full
            .and_then(|value| value.website_url.as_deref())
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .or_else(|| {
                slug.map(|slug| {
                    let path = match props.content_type {
                        ContentType::Resourcepacks => "texture-packs",
                        ContentType::Shaderpacks => "shaders",
                        ContentType::Mods => "mc-mods",
                    };
                    format!("https://www.curseforge.com/minecraft/{path}/{slug}")
                })
            }),
        MarketSource::Modrinth => {
            let id = slug
                .map(str::to_string)
                .or_else(|| project.modrinth_project_id.clone())
                .unwrap_or_else(|| project.id.clone());
            Some(format!(
                "https://modrinth.com/{}/{id}",
                props.content_type.project_type()
            ))
        }
        MarketSource::Local => None,
    };

    let mut loaders: Vec<String> = Vec::new();
    let source_loaders: Vec<String> = match full {
        Some(value) if !value.loaders.is_empty() => value.loaders.clone(),
        _ => props
            .versions
            .iter()
            .flat_map(|version| version.loaders.iter().cloned())
            .collect(),
    };
    let mut seen_loaders = HashSet::new();
    for loader in source_loaders {
        let key = loader.to_lowercase();
        if seen_loaders.insert(key) {
            loaders.push(loader);
        }
    }

    let categories: Vec<(String, String)> = full
        .map(|value| {
            value
                .categories
                .iter()
                .map(|category| {
                    let label = if MARKET_CATEGORIES.contains(&category.as_str()) {
                        category_label(category)
                    } else {
                        capitalize_words(&category.replace('-', " "))
                    };
                    (category.clone(), label)
                })
                .collect()
        })
        .unwrap_or_default();

    let mut links: Vec<LinkRow> = Vec::new();
    if let Some(url) = full
        .and_then(|value| value.discord_url.as_deref())
        .filter(|url| !url.is_empty())
    {
        links.push(LinkRow {
            label: "Discord".to_string(),
            icon: "icons/brand/discord.svg",
            url: url.to_string(),
        });
    }
    if let Some(url) = full
        .and_then(|value| value.issues_url.as_deref())
        .filter(|url| !url.is_empty())
    {
        links.push(LinkRow {
            label: "Problemas".to_string(),
            icon: "icons/ui/flag.svg",
            url: url.to_string(),
        });
    }
    if let Some(url) = full
        .and_then(|value| value.source_url.as_deref())
        .filter(|url| !url.is_empty())
    {
        links.push(LinkRow {
            label: "Código fuente".to_string(),
            icon: "icons/instance/code.svg",
            url: url.to_string(),
        });
    }
    if let Some(url) = full
        .and_then(|value| value.wiki_url.as_deref())
        .filter(|url| !url.is_empty())
    {
        links.push(LinkRow {
            label: "Wiki".to_string(),
            icon: "icons/instance/resources.svg",
            url: url.to_string(),
        });
    }

    let has_loaders = !loaders.is_empty();
    let has_categories = !categories.is_empty();
    let has_links = !links.is_empty();
    let has_technical = source != MarketSource::Local;

    let mut info = div().flex().flex_col().min_w(px(0.0)).w_full();

    let source_is_last = !has_loaders && !has_categories && !has_links && !has_technical;
    let mut source_section = info_section(tokens, "Fuente de mods", source_is_last);
    if let Some(url) = project_url {
        let open = handlers.on_open_url.clone();
        source_section = source_section.child(
            div()
                .id("market-project-source-link")
                .flex()
                .items_center()
                .gap(px(10.0))
                .px(px(8.0))
                .py(px(6.0))
                .rounded(tokens.radius_sm)
                .text_size(px(11.2))
                .text_color(tokens.text_primary)
                .cursor_pointer()
                .hover(|style| style.bg(tokens.surface_hover))
                .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                    cx.stop_propagation();
                    open(url.clone(), window, cx);
                })
                .child(source_icon(tokens, source, 26.0))
                .child(source_name)
                .child(
                    svg()
                        .path("icons/instance/external-link.svg")
                        .size(px(12.0))
                        .text_color(tokens.text_secondary),
                ),
        );
    } else {
        source_section = source_section.child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .px(px(8.0))
                .py(px(6.0))
                .text_size(px(11.2))
                .text_color(tokens.text_primary)
                .child(source_icon(tokens, source, 24.0))
                .child(source_name),
        );
    }
    info = info.child(source_section);

    if has_loaders {
        let is_last = !has_categories && !has_links && !has_technical;
        let mut section = info_section(tokens, "Cargadores de mods", is_last);
        let rows = loaders.into_iter().map(|loader| {
            let key = loader.to_lowercase();
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(6.0))
                .min_w(px(42.0))
                .text_size(px(9.1))
                .text_color(tokens.text_secondary)
                .child(loader_icon(tokens, &key))
                .child(loader_name(&key))
                .into_any_element()
        });
        section = section.child(div().flex().flex_wrap().gap(px(8.0)).children(rows));
        info = info.child(section);
    }

    if has_categories {
        let is_last = !has_links && !has_technical;
        let mut section = info_section(tokens, "Categorías", is_last);
        let chips = categories.into_iter().map(|(id, label)| {
            let icon = if id.eq_ignore_ascii_case("optimization") {
                "icons/ui/performance.svg"
            } else {
                "icons/instance/puzzle.svg"
            };
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .px(px(8.0))
                .py(px(5.0))
                .border_1()
                .border_color(tokens.border)
                .rounded(tokens.radius_sm)
                .text_size(px(10.5))
                .text_color(tokens.text_primary)
                .whitespace_normal()
                .child(
                    svg()
                        .path(icon)
                        .size(px(16.0))
                        .text_color(tokens.text_primary),
                )
                .child(label)
                .into_any_element()
        });
        section = section.child(div().flex().flex_wrap().gap(px(8.0)).children(chips));
        info = info.child(section);
    }

    if has_links {
        let is_last = !has_technical;
        let mut section = info_section(tokens, "Recursos externos", is_last);
        let mut list = div().flex().flex_col().gap(px(2.0));
        for (index, link) in links.into_iter().enumerate() {
            let open = handlers.on_open_url.clone();
            let url = link.url;
            list = list.child(
                div()
                    .id(SharedString::from(format!("market-external-link-{index}")))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .px(px(8.0))
                    .py(px(8.0))
                    .rounded(tokens.radius_sm)
                    .text_size(px(11.2))
                    .text_color(tokens.text_secondary)
                    .cursor_pointer()
                    .hover(|style| style.bg(tokens.surface_hover))
                    .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                        cx.stop_propagation();
                        open(url.clone(), window, cx);
                    })
                    .child(
                        svg()
                            .path(link.icon)
                            .size(px(16.0))
                            .text_color(tokens.text_secondary),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_color(tokens.text_primary)
                            .child(link.label),
                    )
                    .child(
                        svg()
                            .path("icons/instance/external-link.svg")
                            .size(px(12.0))
                            .text_color(tokens.text_secondary),
                    ),
            );
        }
        section = section.child(list);
        info = info.child(section);
    }

    if has_technical {
        let mut section = info_section(tokens, "Información técnica", true);
        let mut cards = div().flex().flex_col().gap(px(8.0)).w_full().min_w(px(0.0));

        let client_raw = full.and_then(|value| value.client_side.as_deref());
        let client_display = side_label(client_raw);
        let client_copy = client_raw
            .filter(|value| !value.trim().is_empty())
            .map(|value| side_label(Some(value)));
        cards = cards.child(technical_card(
            tokens,
            "Lado del cliente",
            "icons/instance/screenshots.svg",
            {
                let left = value_text(tokens, client_display);
                let mut dd = div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .w_full()
                    .min_w(px(0.0))
                    .child(left);
                if let Some(value) = client_copy {
                    dd = dd.child(copy_button(
                        tokens,
                        "market-copy-client",
                        value,
                        copied,
                        handlers.on_copy_value.clone(),
                    ));
                }
                dd.into_any_element()
            },
        ));

        let server_raw = full.and_then(|value| value.server_side.as_deref());
        let server_display = side_label(server_raw);
        let server_copy = server_raw
            .filter(|value| !value.trim().is_empty())
            .map(|value| side_label(Some(value)));
        cards = cards.child(technical_card(
            tokens,
            "Lado del servidor",
            "icons/instance/servers.svg",
            {
                let left = value_text(tokens, server_display);
                let mut dd = div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .w_full()
                    .min_w(px(0.0))
                    .child(left);
                if let Some(value) = server_copy {
                    dd = dd.child(copy_button(
                        tokens,
                        "market-copy-server",
                        value,
                        copied,
                        handlers.on_copy_value.clone(),
                    ));
                }
                dd.into_any_element()
            },
        ));

        let license_id = full
            .and_then(|value| value.license_id.as_deref())
            .filter(|value| !value.trim().is_empty());
        let license_name = full
            .and_then(|value| value.license_name.as_deref())
            .filter(|value| !value.trim().is_empty());
        let license_value = license_id.or(license_name);
        let license_display = license_name.or(license_id);
        let license_url = full
            .and_then(|value| value.license_url.as_deref())
            .filter(|value| !value.trim().is_empty());
        cards = cards.child(technical_card(
            tokens,
            "Licencia",
            "icons/instance/resources.svg",
            {
                let mut dd = div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(8.0))
                    .w_full()
                    .min_w(px(0.0));
                match (license_display, license_url) {
                    (Some(name), Some(url)) => {
                        let open = handlers.on_open_url.clone();
                        let url = url.to_string();
                        dd = dd.child(
                            div()
                                .id("market-license-link")
                                .min_w(px(0.0))
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_color(tokens.text_primary)
                                .underline()
                                .cursor_pointer()
                                .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                                    cx.stop_propagation();
                                    open(url.clone(), window, cx);
                                })
                                .child(name.to_string()),
                        );
                    }
                    (Some(name), None) => {
                        dd = dd.child(value_text(tokens, name.to_string()));
                    }
                    (None, _) => {
                        dd = dd.child(value_text(tokens, "No especificado".to_string()));
                    }
                }
                if let Some(value) = license_value {
                    dd = dd.child(copy_button(
                        tokens,
                        "market-copy-license",
                        value.to_string(),
                        copied,
                        handlers.on_copy_value.clone(),
                    ));
                }
                dd.into_any_element()
            },
        ));

        let project_id = full
            .map(|value| value.id.as_str())
            .filter(|value| !value.trim().is_empty())
            .map(str::to_string)
            .or_else(|| project.modrinth_project_id.clone())
            .or_else(|| project.curseforge_project_id.clone())
            .unwrap_or_else(|| project.id.clone());
        cards = cards.child(technical_card(
            tokens,
            "ID del proyecto",
            "icons/instance/code.svg",
            {
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .w_full()
                    .min_w(px(0.0))
                    .child(copy_button(
                        tokens,
                        "market-copy-project-id",
                        project_id,
                        copied,
                        handlers.on_copy_value.clone(),
                    ))
                    .into_any_element()
            },
        ));

        section = section.child(cards);
        if let Some(status) = props.copied_label.filter(|text| !text.trim().is_empty()) {
            section = section.child(
                div()
                    .mt(px(8.0))
                    .text_size(px(9.8))
                    .text_color(if props.copy_failed {
                        tokens.error
                    } else {
                        tokens.success
                    })
                    .child(status.to_string()),
            );
        }
        info = info.child(section);
    }

    info.into_any_element()
}

fn render_sidebar(
    tokens: &Tokens,
    props: &MarketDetailProps,
    handlers: &MarketDetailHandlers,
    copied: bool,
) -> AnyElement {
    let project = props.project;
    let source = project.source;
    let installed = project.installed.as_ref();
    let own_installed_mod = props.content_type == ContentType::Mods
        && installed.is_some_and(|mod_data| mod_data.pack_name.is_none() && !mod_data.pack_locked);
    let can_manage_versions = own_installed_mod
        && installed
            .and_then(|mod_data| mod_data.project_id.as_deref())
            .is_some_and(|project_id| !project_id.trim().is_empty())
        && matches!(source, MarketSource::Modrinth | MarketSource::CurseForge);

    let current_version = props.versions.iter().find(|version| version.is_installed);
    let latest_version = props
        .versions
        .iter()
        .filter(|version| {
            version.is_compatible_for(props.content_type, props.loader, props.game_version)
        })
        .filter(|version| match version.version_type.as_deref() {
            None | Some("release") => true,
            Some(kind) => {
                current_version.and_then(|current| current.version_type.as_deref()) == Some(kind)
            }
        })
        .max_by(|a, b| a.date_published.cmp(&b.date_published));
    let has_update = latest_version.is_some_and(|latest| {
        !latest.is_installed
            && current_version.is_none_or(|current| latest.date_published > current.date_published)
    });
    let version_actions_disabled = props.local_actions_disabled
        || props.installing
        || props.versions_loading
        || installed.is_none_or(|mod_data| mod_data.sha1.trim().is_empty());

    let mut sidebar = div()
        .flex()
        .flex_col()
        .gap(px(16.0))
        .w_full()
        .min_w(px(0.0));

    if source != MarketSource::Local {
        sidebar = sidebar.child(
            div()
                .flex()
                .flex_col()
                .pb(px(14.0))
                .border_b_1()
                .border_color(tokens.border)
                .child(
                    div()
                        .mb(px(4.0))
                        .text_size(px(8.4))
                        .text_color(tokens.text_secondary)
                        .child(i18n::t("market.detail.downloads").to_uppercase()),
                )
                .child(
                    div()
                        .text_size(px(16.1))
                        .font(tokens.font(tokens.font_weight_bold))
                        .text_color(tokens.text_primary)
                        .child(format_number(project.download_count)),
                ),
        );
    }

    if source != MarketSource::Local || own_installed_mod {
        let mut version_box = div().flex().flex_col().gap(px(6.0)).w_full().min_w(px(0.0));

        if let Some(error) = props.detail_error.filter(|text| !text.trim().is_empty()) {
            version_box = version_box.child(
                div()
                    .w_full()
                    .text_size(px(10.5))
                    .line_height(px(15.75))
                    .text_color(tokens.error)
                    .text_align(gpui::TextAlign::Center)
                    .whitespace_normal()
                    .child(error.to_string()),
            );
        }

        if props.versions_loading {
            version_box = version_box.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .w_full()
                    .child(
                        div()
                            .w(gpui::relative(0.42))
                            .h(px(8.0))
                            .rounded(tokens.radius_sm)
                            .bg(tokens.bg_item_active),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(36.0))
                            .rounded(tokens.radius_sm)
                            .bg(tokens.bg_item_active),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(30.0))
                            .rounded(tokens.radius_sm)
                            .bg(tokens.bg_item_active),
                    ),
            );
        } else if props.versions.is_empty() {
            version_box = version_box.child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(8.0))
                    .w_full()
                    .p(px(10.0))
                    .bg(tokens.bg_input)
                    .border_1()
                    .border_dashed()
                    .border_color(tokens.border)
                    .rounded(tokens.radius_sm)
                    .text_size(px(10.92))
                    .text_color(tokens.text_secondary)
                    .child("No hay versiones disponibles"),
            );
        } else {
            version_box = version_box.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .w_full()
                    .child(
                        div()
                            .text_size(px(9.1))
                            .font(tokens.font(tokens.font_weight_bold))
                            .text_color(tokens.text_secondary)
                            .child(i18n::t("market.detail.selectedVersion").to_uppercase()),
                    )
                    .child(props.version_select.clone()),
            );
        }

        if can_manage_versions {
            let mut management = div().flex().flex_col().gap(px(8.0)).w_full().mt(px(10.0));

            let refresh_disabled =
                props.local_actions_disabled || props.installing || props.versions_loading;
            let refresh = detail_button(
                tokens,
                "market-versions-refresh",
                DetailButtonKind::Secondary,
                refresh_disabled,
                handlers.on_refresh_versions.clone(),
            )
            .w_full()
            .child(
                svg()
                    .path("icons/ui/refresh.svg")
                    .size(px(14.0))
                    .text_color(tokens.text_primary),
            )
            .child("Buscar actualizaciones");
            management = management.child(refresh);

            if has_update {
                let latest = latest_version.expect("has_update implies latest_version");
                let update = detail_button(
                    tokens,
                    "market-versions-update",
                    DetailButtonKind::Primary,
                    version_actions_disabled,
                    handlers.on_update_latest.clone(),
                )
                .w_full()
                .child(
                    svg()
                        .path("icons/ui/download.svg")
                        .size(px(14.0))
                        .text_color(tokens.accent_text),
                )
                .child(format!("Actualizar a {}", latest.version_number));
                management = management.child(update);
            } else if latest_version.is_some_and(|latest| latest.is_installed)
                && !props.versions_loading
            {
                management =
                    management.child(version_hint(tokens, "Tenés la última versión compatible."));
            }

            if let Some(selected) = props.selected_version
                && !selected.is_installed
                && selected.is_compatible_for(props.content_type, props.loader, props.game_version)
            {
                let apply = detail_button(
                    tokens,
                    "market-versions-apply",
                    DetailButtonKind::Secondary,
                    version_actions_disabled,
                    handlers.on_install.clone(),
                )
                .w_full()
                .child("Aplicar versión seleccionada");
                management = management.child(apply);
            }

            management = management.child(version_hint(
                tokens,
                "Reemplaza la versión actual y conserva su estado activado o desactivado.",
            ));
            version_box = version_box.child(management);
        }

        sidebar = sidebar.child(version_box);
    }

    if own_installed_mod && !can_manage_versions {
        sidebar = sidebar.child(version_hint(
            tokens,
            "Este archivo todavía no está vinculado a Modrinth o CurseForge. No se pueden consultar sus versiones.",
        ));
    }

    let mut actions = div()
        .flex()
        .flex_wrap()
        .gap(px(8.0))
        .w_full()
        .min_w(px(0.0));
    if let Some(mod_data) = installed {
        if source == MarketSource::Local {
            let label = mod_data
                .version
                .as_deref()
                .filter(|version| !version.is_empty())
                .map(|version| format!("v{version}"))
                .unwrap_or_else(|| "Ya instalado".to_string());
            actions = actions.child(installed_label(tokens, label).flex_1());

            let locked = mod_data.pack_locked;
            let disabled = props.local_actions_disabled || locked;
            if props.content_type == ContentType::Mods {
                let toggle_label = if project.disabled {
                    "Habilitar"
                } else {
                    "Deshabilitar"
                };
                actions = actions.child(
                    detail_button(
                        tokens,
                        "market-detail-toggle",
                        DetailButtonKind::Secondary,
                        disabled,
                        handlers.on_toggle_enabled.clone(),
                    )
                    .flex_1()
                    .child(toggle_label),
                );
            } else {
                actions = actions.child(
                    installed_label(
                        tokens,
                        "Estos paquetes están instalados. Su activación se configura dentro de Minecraft.",
                    )
                    .flex_1(),
                );
            }
            actions = actions.child(
                detail_button(
                    tokens,
                    "market-detail-uninstall",
                    DetailButtonKind::Danger,
                    disabled,
                    handlers.on_uninstall.clone(),
                )
                .flex_1()
                .child("Desinstalar"),
            );
        } else {
            actions = actions.child(installed_label(tokens, "Ya instalado").flex_1());
        }
    } else if let Some(selected) = props.selected_version {
        let disabled = props.installing
            || (props.content_type != ContentType::Mods
                && selected.primary_file_url.trim().is_empty()
                && source != MarketSource::CurseForge);
        let mut install = detail_button(
            tokens,
            "market-detail-install",
            DetailButtonKind::Primary,
            disabled,
            handlers.on_install.clone(),
        )
        .flex_1();
        if props.installing {
            install = install.child(spinner(tokens.accent_text));
        }
        install = install.child("Instalar");
        actions = actions.child(install);
    }
    sidebar = sidebar.child(actions);

    let local_error = if source == MarketSource::Local {
        props.local_action_error
    } else {
        None
    };
    if let Some(error) = props
        .action_error
        .filter(|text| !text.trim().is_empty())
        .or_else(|| local_error.filter(|text| !text.trim().is_empty()))
    {
        sidebar = sidebar.child(action_error(tokens, error));
    }

    sidebar = sidebar.child(render_project_info(tokens, props, handlers, copied));

    sidebar.into_any_element()
}

pub fn render_detail(props: MarketDetailProps, handlers: MarketDetailHandlers) -> AnyElement {
    let tokens = props.tokens;
    let compact = props.available_width < 700.0;
    let copied = props
        .copied_label
        .is_some_and(|text| !text.trim().is_empty())
        && !props.copy_failed;

    let page_padding_x = if compact { 14.0 } else { 24.0 };
    let mut header = div()
        .flex()
        .items_center()
        .justify_between()
        .flex_wrap()
        .gap(px(10.0))
        .flex_shrink_0()
        .px(px(page_padding_x))
        .py(px(if compact { 10.0 } else { 12.0 }))
        .bg(tokens.bg_sidebar)
        .border_b_1()
        .border_color(tokens.border);

    let close = handlers.on_close.clone();
    let back = div()
        .id("market-detail-back")
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .px(px(10.0))
        .py(px(7.0))
        .border_1()
        .border_color(tokens.border)
        .rounded(tokens.radius_sm)
        .bg(gpui::hsla(0.0, 0.0, 0.0, 0.0))
        .text_size(px(11.2))
        .text_color(tokens.text_secondary)
        .cursor_pointer()
        .hover(|style| {
            style
                .bg(tokens.surface_hover)
                .text_color(tokens.text_primary)
        })
        .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
            cx.stop_propagation();
            close(window, cx);
        })
        .child(
            svg()
                .path("icons/ui/chevron-left.svg")
                .size(px(16.0))
                .text_color(tokens.text_secondary),
        )
        .child("Volver al catálogo");
    header = header.child(back);

    if props.versions_loading {
        header = header.child(
            div()
                .w(px(132.0))
                .h(px(12.0))
                .rounded(tokens.radius_sm)
                .bg(tokens.bg_item_active),
        );
    }

    let hero = render_hero(tokens, &props, compact);
    let sidebar = render_sidebar(tokens, &props, &handlers, copied);
    let content = render_content(tokens, &props);

    let columns = if compact {
        div()
            .flex()
            .flex_col()
            .gap(px(20.0))
            .w_full()
            .min_w(px(0.0))
            .child(hero)
            .child(sidebar)
            .child(content)
            .into_any_element()
    } else {
        div()
            .flex()
            .items_start()
            .gap(px(24.0))
            .w_full()
            .min_w(px(0.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(24.0))
                    .flex_1()
                    .min_w(px(0.0))
                    .child(hero)
                    .child(content),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .w(px(270.0))
                    .min_w(px(0.0))
                    .child(sidebar),
            )
            .into_any_element()
    };

    let mut scroll = div()
        .id("market-detail-scroll")
        .flex()
        .flex_col()
        .flex_1()
        .min_h(px(0.0))
        .w_full()
        .min_w(px(0.0))
        .overflow_y_scroll()
        .gap(px(if compact { 18.0 } else { 24.0 }));
    scroll = if compact {
        scroll.px(px(14.0)).pt(px(16.0)).pb(px(16.0))
    } else {
        scroll.p(px(24.0))
    };

    div()
        .flex()
        .flex_col()
        .size_full()
        .min_h(px(0.0))
        .overflow_hidden()
        .bg(tokens.bg_main)
        .child(header)
        .child(scroll.child(columns))
        .into_any_element()
}
