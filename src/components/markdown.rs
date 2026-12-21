use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::{
    Animation, AnimationExt, AnyElement, ElementId, FontStyle, Hsla, InteractiveText, IntoElement,
    ObjectFit, ParentElement, RenderImage, SharedString, Styled, StyledImage, StyledText, TextRun,
    UnderlineStyle, div, img, px,
};
use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

use crate::theme::Tokens;

type MarkdownRuns = (String, Vec<TextRun>, Vec<(Range<usize>, String)>);

struct MarkdownMedia<'a> {
    images: &'a HashMap<String, Arc<RenderImage>>,
    image_errors: Option<&'a HashSet<String>>,
    max_image_width: f32,
}

pub fn resolve_url(url: &str, base_url: Option<&str>) -> String {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return trimmed.to_string();
    }
    if let Ok(absolute) = url::Url::parse(trimmed) {
        return absolute.to_string();
    }
    let Some(base_url) = base_url else {
        return trimmed.to_string();
    };
    url::Url::parse(base_url)
        .ok()
        .and_then(|base| base.join(trimmed).ok())
        .map(|resolved| resolved.to_string())
        .unwrap_or_else(|| trimmed.to_string())
}

fn resolve_inlines(inlines: &mut [Inline], base_url: Option<&str>) {
    for inline in inlines {
        match inline {
            Inline::Image { url, .. } => *url = resolve_url(url, base_url),
            Inline::Text { style, .. } => {
                if let Some(url) = style.url.as_mut() {
                    *url = resolve_url(url, base_url);
                }
            }
        }
    }
}

fn resolve_blocks(blocks: &mut [Block], base_url: Option<&str>) {
    for block in blocks {
        match block {
            Block::Paragraph(inlines) | Block::Heading(_, inlines) => {
                resolve_inlines(inlines, base_url)
            }
            Block::Quote(children) => resolve_blocks(children, base_url),
            Block::List { items, .. } => {
                for item in items {
                    resolve_blocks(item, base_url);
                }
            }
            Block::Table { header, rows } => {
                for cell in header {
                    resolve_inlines(cell, base_url);
                }
                for row in rows {
                    for cell in row {
                        resolve_inlines(cell, base_url);
                    }
                }
            }
            Block::Code(_) | Block::Rule => {}
        }
    }
}

#[derive(Clone, Default)]
struct InlineStyle {
    bold: bool,
    italic: bool,
    strike: bool,
    link: bool,
    url: Option<String>,
}

#[derive(Clone)]
enum Inline {
    Text {
        text: String,
        style: InlineStyle,
        code: bool,
    },
    Image {
        url: String,
        alt: String,
    },
}

enum Block {
    Paragraph(Vec<Inline>),
    Heading(u8, Vec<Inline>),
    Code(String),
    Quote(Vec<Block>),
    List {
        ordered: bool,
        start: u64,
        items: Vec<Vec<Block>>,
    },
    Table {
        header: Vec<Vec<Inline>>,
        rows: Vec<Vec<Vec<Inline>>>,
    },
    Rule,
}

enum ContainerKind {
    Root,
    Quote,
    Item,
}

enum Frame {
    Container {
        kind: ContainerKind,
        blocks: Vec<Block>,
    },
    List {
        ordered: bool,
        start: u64,
        items: Vec<Vec<Block>>,
    },
    Paragraph {
        inlines: Vec<Inline>,
        implicit: bool,
    },
    Heading {
        level: u8,
        inlines: Vec<Inline>,
    },
    CodeBlock {
        text: String,
    },
    Table {
        header: Vec<Vec<Inline>>,
        rows: Vec<Vec<Vec<Inline>>>,
        current_row: Vec<Vec<Inline>>,
        current_cell: Option<Vec<Inline>>,
        in_head: bool,
    },
}

struct PendingImage {
    url: String,
    alt: String,
}

#[derive(Default)]
struct InlineState {
    bold: usize,
    italic: usize,
    strike: usize,
    link_depth: usize,
    link_targets: Vec<String>,
    images: Vec<PendingImage>,
}

fn markdown_options() -> Options {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TASKLISTS);
    options.insert(Options::ENABLE_FOOTNOTES);
    options
}

fn heading_number(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

fn current_style(state: &InlineState) -> InlineStyle {
    InlineStyle {
        bold: state.bold > 0,
        italic: state.italic > 0,
        strike: state.strike > 0,
        link: state.link_depth > 0,
        url: state.link_targets.last().cloned(),
    }
}

fn push_block(frames: &mut [Frame], block: Block) {
    if let Some(Frame::Container { blocks, .. }) = frames.last_mut() {
        blocks.push(block);
    }
}

fn flush_implicit_paragraph(frames: &mut Vec<Frame>) {
    let Some(Frame::Paragraph { implicit: true, .. }) = frames.last() else {
        return;
    };
    if let Some(Frame::Paragraph { inlines, .. }) = frames.pop()
        && !inlines.is_empty()
    {
        push_block(frames, Block::Paragraph(inlines));
    }
}

fn push_inline(frames: &mut Vec<Frame>, inline: Inline) {
    if matches!(frames.last(), Some(Frame::Container { .. })) {
        frames.push(Frame::Paragraph {
            inlines: Vec::new(),
            implicit: true,
        });
    }
    match frames.last_mut() {
        Some(Frame::Paragraph { inlines, .. }) | Some(Frame::Heading { inlines, .. }) => {
            inlines.push(inline);
        }
        Some(Frame::Table { current_cell, .. }) => {
            current_cell.get_or_insert_with(Vec::new).push(inline);
        }
        _ => {}
    }
}

fn close_paragraph(frames: &mut Vec<Frame>) {
    if !matches!(frames.last(), Some(Frame::Paragraph { .. })) {
        return;
    }
    if let Some(Frame::Paragraph { inlines, .. }) = frames.pop()
        && !inlines.is_empty()
    {
        push_block(frames, Block::Paragraph(inlines));
    }
}

fn close_heading(frames: &mut Vec<Frame>) {
    if !matches!(frames.last(), Some(Frame::Heading { .. })) {
        return;
    }
    if let Some(Frame::Heading { level, inlines }) = frames.pop()
        && !inlines.is_empty()
    {
        push_block(frames, Block::Heading(level, inlines));
    }
}

fn close_container(frames: &mut Vec<Frame>, kind: ContainerKind) {
    flush_implicit_paragraph(frames);
    let expected = match kind {
        ContainerKind::Quote => {
            matches!(
                frames.last(),
                Some(Frame::Container {
                    kind: ContainerKind::Quote,
                    ..
                })
            )
        }
        ContainerKind::Item => matches!(
            frames.last(),
            Some(Frame::Container {
                kind: ContainerKind::Item,
                ..
            })
        ),
        ContainerKind::Root => false,
    };
    if !expected {
        return;
    }
    if let Some(Frame::Container {
        blocks,
        kind: closed,
    }) = frames.pop()
    {
        match closed {
            ContainerKind::Quote => push_block(frames, Block::Quote(blocks)),
            ContainerKind::Item => {
                if let Some(Frame::List { items, .. }) = frames.last_mut() {
                    items.push(blocks);
                }
            }
            ContainerKind::Root => {}
        }
    }
}

fn close_list(frames: &mut Vec<Frame>) {
    if !matches!(frames.last(), Some(Frame::List { .. })) {
        return;
    }
    if let Some(Frame::List {
        ordered,
        start,
        items,
    }) = frames.pop()
    {
        push_block(
            frames,
            Block::List {
                ordered,
                start,
                items,
            },
        );
    }
}

fn close_code_block(frames: &mut Vec<Frame>) {
    if !matches!(frames.last(), Some(Frame::CodeBlock { .. })) {
        return;
    }
    if let Some(Frame::CodeBlock { text }) = frames.pop() {
        push_block(frames, Block::Code(text.trim_end_matches('\n').to_string()));
    }
}

fn close_table(frames: &mut Vec<Frame>) {
    if !matches!(frames.last(), Some(Frame::Table { .. })) {
        return;
    }
    if let Some(Frame::Table { header, rows, .. }) = frames.pop() {
        push_block(frames, Block::Table { header, rows });
    }
}

fn close_table_cell(frames: &mut [Frame]) {
    if let Some(Frame::Table {
        current_row,
        current_cell,
        ..
    }) = frames.last_mut()
        && let Some(cell) = current_cell.take()
    {
        current_row.push(cell);
    }
}

fn close_table_row(frames: &mut [Frame]) {
    if let Some(Frame::Table {
        header,
        rows,
        current_row,
        in_head,
        ..
    }) = frames.last_mut()
    {
        let row = std::mem::take(current_row);
        if !row.is_empty() {
            if *in_head {
                *header = row;
            } else {
                rows.push(row);
            }
        }
    }
}

fn close_table_head(frames: &mut [Frame]) {
    if let Some(Frame::Table {
        header,
        current_row,
        in_head,
        ..
    }) = frames.last_mut()
    {
        if !current_row.is_empty() {
            *header = std::mem::take(current_row);
        }
        *in_head = false;
    }
}

fn parse_blocks(source: &str) -> Vec<Block> {
    let mut frames = vec![Frame::Container {
        kind: ContainerKind::Root,
        blocks: Vec::new(),
    }];
    let mut state = InlineState::default();

    for event in Parser::new_ext(source, markdown_options()) {
        match event {
            Event::Start(tag) => match tag {
                Tag::Paragraph => {
                    flush_implicit_paragraph(&mut frames);
                    frames.push(Frame::Paragraph {
                        inlines: Vec::new(),
                        implicit: false,
                    });
                }
                Tag::Heading { level, .. } => {
                    flush_implicit_paragraph(&mut frames);
                    frames.push(Frame::Heading {
                        level: heading_number(level),
                        inlines: Vec::new(),
                    });
                }
                Tag::BlockQuote(_) => {
                    flush_implicit_paragraph(&mut frames);
                    frames.push(Frame::Container {
                        kind: ContainerKind::Quote,
                        blocks: Vec::new(),
                    });
                }
                Tag::CodeBlock(CodeBlockKind::Fenced(_) | CodeBlockKind::Indented) => {
                    flush_implicit_paragraph(&mut frames);
                    frames.push(Frame::CodeBlock {
                        text: String::new(),
                    });
                }
                Tag::List(start) => {
                    flush_implicit_paragraph(&mut frames);
                    let ordered = start.is_some();
                    frames.push(Frame::List {
                        ordered,
                        start: start.unwrap_or(1),
                        items: Vec::new(),
                    });
                }
                Tag::Item => {
                    flush_implicit_paragraph(&mut frames);
                    frames.push(Frame::Container {
                        kind: ContainerKind::Item,
                        blocks: Vec::new(),
                    });
                }
                Tag::Table(_) => {
                    flush_implicit_paragraph(&mut frames);
                    frames.push(Frame::Table {
                        header: Vec::new(),
                        rows: Vec::new(),
                        current_row: Vec::new(),
                        current_cell: None,
                        in_head: false,
                    });
                }
                Tag::TableHead => {
                    if let Some(Frame::Table {
                        in_head,
                        current_row,
                        ..
                    }) = frames.last_mut()
                    {
                        *in_head = true;
                        current_row.clear();
                    }
                }
                Tag::TableRow => {
                    if let Some(Frame::Table { current_row, .. }) = frames.last_mut() {
                        current_row.clear();
                    }
                }
                Tag::TableCell => {
                    if let Some(Frame::Table { current_cell, .. }) = frames.last_mut() {
                        *current_cell = Some(Vec::new());
                    }
                }
                Tag::HtmlBlock => flush_implicit_paragraph(&mut frames),
                Tag::Strong => state.bold += 1,
                Tag::Emphasis => state.italic += 1,
                Tag::Strikethrough => state.strike += 1,
                Tag::Link { dest_url, .. } => {
                    state.link_depth += 1;
                    state.link_targets.push(dest_url.trim().to_string());
                }
                Tag::Image { dest_url, .. } => state.images.push(PendingImage {
                    url: dest_url.trim().to_string(),
                    alt: String::new(),
                }),
                _ => {}
            },
            Event::End(tag) => match tag {
                TagEnd::Paragraph => close_paragraph(&mut frames),
                TagEnd::Heading(_) => close_heading(&mut frames),
                TagEnd::BlockQuote(_) => close_container(&mut frames, ContainerKind::Quote),
                TagEnd::CodeBlock => close_code_block(&mut frames),
                TagEnd::List(_) => close_list(&mut frames),
                TagEnd::Item => close_container(&mut frames, ContainerKind::Item),
                TagEnd::Table => close_table(&mut frames),
                TagEnd::TableHead => close_table_head(&mut frames),
                TagEnd::TableRow => close_table_row(&mut frames),
                TagEnd::TableCell => close_table_cell(&mut frames),
                TagEnd::HtmlBlock => flush_implicit_paragraph(&mut frames),
                TagEnd::Strong => state.bold = state.bold.saturating_sub(1),
                TagEnd::Emphasis => state.italic = state.italic.saturating_sub(1),
                TagEnd::Strikethrough => state.strike = state.strike.saturating_sub(1),
                TagEnd::Link => {
                    state.link_depth = state.link_depth.saturating_sub(1);
                    state.link_targets.pop();
                }
                TagEnd::Image => {
                    if let Some(image) = state.images.pop() {
                        push_inline(
                            &mut frames,
                            Inline::Image {
                                url: image.url,
                                alt: image.alt.trim().to_string(),
                            },
                        );
                    }
                }
                _ => {}
            },
            Event::Text(text) => {
                if let Some(Frame::CodeBlock { text: code }) = frames.last_mut() {
                    code.push_str(&text);
                } else if let Some(image) = state.images.last_mut() {
                    image.alt.push_str(&text);
                } else {
                    push_inline(
                        &mut frames,
                        Inline::Text {
                            text: text.into_string(),
                            style: current_style(&state),
                            code: false,
                        },
                    );
                }
            }
            Event::Code(code) => {
                if let Some(image) = state.images.last_mut() {
                    image.alt.push_str(&code);
                } else {
                    push_inline(
                        &mut frames,
                        Inline::Text {
                            text: code.into_string(),
                            style: current_style(&state),
                            code: true,
                        },
                    );
                }
            }
            Event::SoftBreak => {
                if let Some(image) = state.images.last_mut() {
                    image.alt.push(' ');
                } else {
                    push_inline(
                        &mut frames,
                        Inline::Text {
                            text: " ".to_string(),
                            style: current_style(&state),
                            code: false,
                        },
                    );
                }
            }
            Event::HardBreak => {
                if let Some(image) = state.images.last_mut() {
                    image.alt.push('\n');
                } else {
                    push_inline(
                        &mut frames,
                        Inline::Text {
                            text: "\n".to_string(),
                            style: current_style(&state),
                            code: false,
                        },
                    );
                }
            }
            Event::TaskListMarker(checked) => {
                if state.images.is_empty() {
                    push_inline(
                        &mut frames,
                        Inline::Text {
                            text: if checked { "[x] " } else { "[ ] " }.to_string(),
                            style: current_style(&state),
                            code: false,
                        },
                    );
                }
            }
            Event::Rule => {
                flush_implicit_paragraph(&mut frames);
                push_block(&mut frames, Block::Rule);
            }
            Event::Html(html) | Event::InlineHtml(html) => {
                if !state.images.is_empty() {
                    continue;
                }
                let html_images = extract_html_images(&html);
                if html_images.is_empty() {
                    let text = strip_html_tags(&html);
                    if !text.is_empty() {
                        push_inline(
                            &mut frames,
                            Inline::Text {
                                text,
                                style: current_style(&state),
                                code: false,
                            },
                        );
                    }
                } else {
                    for (alt, url) in html_images {
                        push_inline(&mut frames, Inline::Image { url, alt });
                    }
                }
            }
            Event::FootnoteReference(name) => {
                if state.images.is_empty() {
                    push_inline(
                        &mut frames,
                        Inline::Text {
                            text: format!("[{name}]"),
                            style: current_style(&state),
                            code: false,
                        },
                    );
                }
            }
            Event::InlineMath(text) | Event::DisplayMath(text) => {
                if state.images.is_empty() {
                    push_inline(
                        &mut frames,
                        Inline::Text {
                            text: text.into_string(),
                            style: current_style(&state),
                            code: true,
                        },
                    );
                }
            }
        }
    }

    flush_implicit_paragraph(&mut frames);
    match frames.into_iter().next() {
        Some(Frame::Container { blocks, .. }) => blocks,
        _ => Vec::new(),
    }
}

fn html_attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut search_from = 0;
    while let Some(rel) = lower[search_from..].find(name) {
        let index = search_from + rel;
        let before_ok = index == 0 || lower.as_bytes()[index - 1].is_ascii_whitespace();
        let after = index + name.len();
        let remainder = lower.get(after..)?;
        let trimmed = remainder.trim_start();
        if before_ok && trimmed.starts_with('=') {
            let eq = after + (remainder.len() - trimmed.len());
            let rest = tag.get(eq + 1..)?;
            let trimmed_value = rest.trim_start();
            let value_start = eq + 1 + (rest.len() - trimmed_value.len());
            let first = tag.get(value_start..)?.chars().next()?;
            if first == '"' || first == '\'' {
                let content_start = value_start + 1;
                let end = tag.get(content_start..)?.find(first)?;
                return Some(tag[content_start..content_start + end].trim().to_string());
            }
            let end = tag[value_start..]
                .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
                .unwrap_or(tag.len() - value_start);
            let value = tag[value_start..value_start + end].trim();
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
        let next = index + name.len();
        if next >= lower.len() {
            break;
        }
        search_from = next;
    }
    None
}

fn parse_html_img(tag: &str) -> Option<(String, String)> {
    if !tag.trim_start().to_ascii_lowercase().starts_with("<img") {
        return None;
    }
    let src = html_attr(tag, "src")?;
    if src.is_empty() {
        return None;
    }
    let alt = html_attr(tag, "alt").unwrap_or_default();
    Some((alt, src))
}

fn extract_html_images(html: &str) -> Vec<(String, String)> {
    let mut images = Vec::new();
    let lower = html.to_ascii_lowercase();
    let mut search = 0;
    while let Some(rel) = lower[search..].find("<img") {
        let start = search + rel;
        let Some(end_rel) = html[start..].find('>') else {
            break;
        };
        let tag = &html[start..=start + end_rel];
        if let Some(image) = parse_html_img(tag) {
            images.push(image);
        }
        search = start + end_rel + 1;
    }
    images
}

fn strip_html_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

pub fn extract_image_urls(source: &str) -> Vec<String> {
    extract_image_urls_with_base(source, None)
}

pub fn extract_image_urls_with_base(source: &str, base_url: Option<&str>) -> Vec<String> {
    let mut urls = Vec::new();
    let mut seen = HashSet::new();
    for event in Parser::new_ext(source, markdown_options()) {
        match event {
            Event::Start(Tag::Image { dest_url, .. }) => {
                let url = resolve_url(&dest_url, base_url);
                if !url.is_empty() && seen.insert(url.clone()) {
                    urls.push(url);
                }
            }
            Event::Html(html) | Event::InlineHtml(html) => {
                for (_, url) in extract_html_images(&html) {
                    let url = resolve_url(&url, base_url);
                    if !url.is_empty() && seen.insert(url.clone()) {
                        urls.push(url);
                    }
                }
            }
            _ => {}
        }
    }
    urls
}

fn build_runs(tokens: &Tokens, inlines: &[Inline], color: Hsla, force_bold: bool) -> MarkdownRuns {
    let mut text = String::new();
    let mut runs = Vec::new();
    let mut links: Vec<(Range<usize>, String)> = Vec::new();
    for inline in inlines {
        let Inline::Text {
            text: segment,
            style,
            code,
        } = inline
        else {
            continue;
        };
        if segment.is_empty() {
            continue;
        }
        let start = text.len();
        text.push_str(segment);
        let bold = force_bold || style.bold;
        let weight = if bold {
            tokens.font_weight_bold
        } else {
            tokens.font_weight_normal
        };
        let mut font = if *code {
            let mut font = tokens.mono_font();
            font.weight = weight;
            font
        } else {
            tokens.font(weight)
        };
        if style.italic {
            font.style = FontStyle::Italic;
        }
        let run_color = if style.link { tokens.accent } else { color };
        runs.push(TextRun {
            len: segment.len(),
            font,
            color: run_color,
            background_color: code.then_some(tokens.surface_hover),
            underline: style.link.then_some(UnderlineStyle {
                color: Some(run_color),
                thickness: px(1.0),
                wavy: false,
            }),
            strikethrough: style.strike.then_some(gpui::StrikethroughStyle {
                color: Some(run_color),
                thickness: px(1.0),
            }),
        });
        if style.link
            && let Some(url) = style.url.as_ref().filter(|url| !url.is_empty())
        {
            links.push((start..text.len(), url.clone()));
        }
    }
    (text, runs, links)
}

fn styled_text_element(
    tokens: &Tokens,
    inlines: &[Inline],
    size: f32,
    color: Hsla,
    force_bold: bool,
) -> Option<AnyElement> {
    let (text, runs, links) = build_runs(tokens, inlines, color, force_bold);
    if text.is_empty() {
        return None;
    }
    let styled = StyledText::new(SharedString::from(text)).with_runs(runs);
    let content: AnyElement = if links.is_empty() {
        styled.into_any_element()
    } else {
        let ranges: Vec<Range<usize>> = links.iter().map(|(range, _)| range.clone()).collect();
        let urls: Vec<String> = links.into_iter().map(|(_, url)| url).collect();
        let mut hasher = DefaultHasher::new();
        ranges.hash(&mut hasher);
        urls.hash(&mut hasher);
        let id = ElementId::Name(SharedString::from(format!(
            "markdown-inline-{:x}",
            hasher.finish()
        )));
        InteractiveText::new(id, styled)
            .on_click(ranges, move |index, _window, _cx| {
                if let Some(url) = urls.get(index) {
                    let _ = open::that_detached(url);
                }
            })
            .into_any_element()
    };
    Some(
        div()
            .w_full()
            .min_w(px(0.0))
            .text_size(px(size))
            .line_height(px(size * 1.6))
            .text_color(color)
            .font(tokens.font(tokens.font_weight_normal))
            .whitespace_normal()
            .child(content)
            .into_any_element(),
    )
}

fn render_inlines(
    tokens: &Tokens,
    inlines: &[Inline],
    size: f32,
    color: Hsla,
    force_bold: bool,
    media: &MarkdownMedia,
) -> Option<AnyElement> {
    let has_images = inlines
        .iter()
        .any(|inline| matches!(inline, Inline::Image { .. }));
    if !has_images {
        return styled_text_element(tokens, inlines, size, color, force_bold);
    }

    let mut children = Vec::new();
    let mut group = Vec::new();
    for inline in inlines {
        match inline {
            Inline::Image { url, alt } => {
                if !group.is_empty() {
                    if let Some(element) =
                        styled_text_element(tokens, &group, size, color, force_bold)
                    {
                        children.push(element);
                    }
                    group.clear();
                }
                children.push(render_image(tokens, url, alt, media));
            }
            _ => group.push(inline.clone()),
        }
    }
    if !group.is_empty()
        && let Some(element) = styled_text_element(tokens, &group, size, color, force_bold)
    {
        children.push(element);
    }
    if children.is_empty() {
        return None;
    }
    Some(
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .w_full()
            .min_w(px(0.0))
            .children(children)
            .into_any_element(),
    )
}

fn is_video_url(url: &str) -> bool {
    let lower = url
        .split(['?', '#'])
        .next()
        .unwrap_or(url)
        .to_ascii_lowercase();
    [".mp4", ".webm", ".mov"]
        .iter()
        .any(|extension| lower.ends_with(extension))
}

fn render_image(tokens: &Tokens, url: &str, alt: &str, media: &MarkdownMedia) -> AnyElement {
    let video = is_video_url(url);
    if !video {
        if let Some(image) = media.images.get(url) {
            let size = image.size(0);
            let natural_width = size.width.0.max(1) as f32;
            let natural_height = size.height.0.max(1) as f32;
            let max_width = media.max_image_width.max(80.0);
            let scale = (max_width / natural_width).min(1.0);
            let width = natural_width * scale;
            let height = natural_height * scale;
            return img(image.clone())
                .w(px(width))
                .h(px(height))
                .object_fit(ObjectFit::Contain)
                .rounded(tokens.radius_sm)
                .into_any_element();
        }
        if media
            .image_errors
            .is_some_and(|errors| errors.contains(url))
        {
            let label = if !alt.trim().is_empty() {
                alt.trim().to_string()
            } else {
                crate::services::i18n::t("markdown.imageError")
            };
            return div()
                .max_w(px(media.max_image_width.max(80.0)))
                .flex()
                .items_center()
                .justify_center()
                .px(px(12.0))
                .py(px(10.0))
                .rounded(tokens.radius_sm)
                .border_1()
                .border_color(tokens.border)
                .bg(tokens.bg_card)
                .text_size(px(10.5))
                .text_color(tokens.text_muted)
                .child(label)
                .into_any_element();
        }
        let mut hasher = DefaultHasher::new();
        url.hash(&mut hasher);
        let id = hasher.finish();
        let skeleton_width = media.max_image_width.clamp(80.0, 600.0);
        return div()
            .w_full()
            .max_w(px(skeleton_width))
            .aspect_ratio(16.0 / 9.0)
            .rounded(tokens.radius_sm)
            .bg(tokens.text_secondary.opacity(0.16))
            .with_animation(
                ("readme-image-skeleton", id as usize),
                Animation::new(Duration::from_millis(1700)).repeat(),
                |this, delta| {
                    let wave = 1.0 - (2.0 * delta - 1.0).abs();
                    this.opacity(0.70 + 0.30 * wave)
                },
            )
            .into_any_element();
    }
    let label = if !alt.trim().is_empty() {
        alt.trim().to_string()
    } else {
        crate::services::i18n::t("markdown.video")
    };
    div()
        .max_w(px(media.max_image_width.max(80.0)))
        .flex()
        .items_center()
        .justify_center()
        .px(px(12.0))
        .py(px(10.0))
        .rounded(tokens.radius_sm)
        .border_1()
        .border_color(tokens.border)
        .bg(tokens.bg_card)
        .text_size(px(10.5))
        .text_color(tokens.text_muted)
        .child(label)
        .into_any_element()
}

fn render_table(
    tokens: &Tokens,
    header: &[Vec<Inline>],
    rows: &[Vec<Vec<Inline>>],
    media: &MarkdownMedia,
) -> AnyElement {
    let columns = header
        .len()
        .max(rows.iter().map(Vec::len).max().unwrap_or(0));
    let render_row = |cells: &[Vec<Inline>], is_header: bool| -> AnyElement {
        let mut row = div().flex().w_full();
        if is_header {
            row = row.bg(tokens.surface_raised);
        }
        for index in 0..columns {
            let content = cells
                .get(index)
                .and_then(|inlines| {
                    render_inlines(
                        tokens,
                        inlines,
                        11.9,
                        if is_header {
                            tokens.text_primary
                        } else {
                            tokens.text_secondary
                        },
                        is_header,
                        media,
                    )
                })
                .unwrap_or_else(|| div().into_any_element());
            row = row.child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .px(px(8.0))
                    .py(px(6.0))
                    .when(index + 1 < columns, |this| {
                        this.border_r_1().border_color(tokens.border)
                    })
                    .child(content),
            );
        }
        row.into_any_element()
    };

    let mut table = div()
        .w_full()
        .min_w(px(0.0))
        .rounded(tokens.radius_sm)
        .border_1()
        .border_color(tokens.border)
        .overflow_hidden();
    if !header.is_empty() {
        table = table.child(
            div()
                .border_b_1()
                .border_color(tokens.border)
                .child(render_row(header, true)),
        );
    }
    for (row_index, cells) in rows.iter().enumerate() {
        let is_last = row_index + 1 == rows.len();
        table = table.child(
            div()
                .when(!is_last, |this| {
                    this.border_b_1().border_color(tokens.border)
                })
                .child(render_row(cells, false)),
        );
    }
    table.into_any_element()
}

fn render_blocks(
    tokens: &Tokens,
    blocks: &[Block],
    depth: usize,
    media: &MarkdownMedia,
) -> Vec<AnyElement> {
    let mut elements = Vec::new();
    for block in blocks {
        match block {
            Block::Paragraph(inlines) => {
                if let Some(element) =
                    render_inlines(tokens, inlines, 12.9, tokens.text_secondary, false, media)
                {
                    elements.push(element);
                }
            }
            Block::Heading(level, inlines) => {
                let (size, mt) = match level {
                    1 => (16.1, 8.0),
                    2 => (14.8, 6.0),
                    3 => (13.5, 4.0),
                    _ => (12.9, 2.0),
                };
                if let Some(element) =
                    render_inlines(tokens, inlines, size, tokens.text_primary, true, media)
                {
                    elements.push(div().w_full().mt(px(mt)).child(element).into_any_element());
                }
            }
            Block::Code(code) => {
                elements.push(
                    div()
                        .w_full()
                        .p(px(10.0))
                        .rounded(tokens.radius_sm)
                        .border_1()
                        .border_color(tokens.border)
                        .bg(tokens.surface_raised)
                        .text_size(px(11.9))
                        .line_height(px(19.04))
                        .font(tokens.mono_font())
                        .text_color(tokens.text_secondary)
                        .whitespace_normal()
                        .child(code.clone())
                        .into_any_element(),
                );
            }
            Block::Quote(children) => {
                elements.push(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .w_full()
                        .pl(px(10.0))
                        .border_l(px(3.0))
                        .border_color(tokens.accent)
                        .children(render_blocks(tokens, children, depth + 1, media))
                        .into_any_element(),
                );
            }
            Block::List {
                ordered,
                start,
                items,
            } => {
                let rows = items.iter().enumerate().map(|(index, item)| {
                    let marker = if *ordered {
                        format!("{}.", start + index as u64)
                    } else {
                        "•".to_string()
                    };
                    div()
                        .flex()
                        .items_start()
                        .gap(px(8.0))
                        .w_full()
                        .child(
                            div()
                                .w(px(18.0))
                                .flex_shrink_0()
                                .text_size(px(12.9))
                                .line_height(px(20.64))
                                .text_color(tokens.text_tertiary)
                                .child(marker),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(4.0))
                                .flex_1()
                                .min_w(px(0.0))
                                .children(render_blocks(tokens, item, depth + 1, media)),
                        )
                        .into_any_element()
                });
                elements.push(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .w_full()
                        .when(depth > 0, |this| this.pl(px(8.0)))
                        .children(rows)
                        .into_any_element(),
                );
            }
            Block::Table { header, rows } => {
                elements.push(render_table(tokens, header, rows, media));
            }
            Block::Rule => {
                elements.push(
                    div()
                        .w_full()
                        .h(px(1.0))
                        .my(px(4.0))
                        .bg(tokens.border)
                        .into_any_element(),
                );
            }
        }
    }
    elements
}

pub fn render_markdown(tokens: &Tokens, source: &str) -> AnyElement {
    let images = HashMap::new();
    render_markdown_with_images(tokens, source, &images)
}

pub fn render_markdown_with_images(
    tokens: &Tokens,
    source: &str,
    images: &HashMap<String, Arc<RenderImage>>,
) -> AnyElement {
    render_markdown_with_media(tokens, source, images, None, None, 600.0)
}

pub fn render_markdown_with_media(
    tokens: &Tokens,
    source: &str,
    images: &HashMap<String, Arc<RenderImage>>,
    image_errors: Option<&HashSet<String>>,
    base_url: Option<&str>,
    max_image_width: f32,
) -> AnyElement {
    let mut blocks = parse_blocks(source);
    resolve_blocks(&mut blocks, base_url);
    let media = MarkdownMedia {
        images,
        image_errors,
        max_image_width,
    };
    div()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .w_full()
        .min_w(px(0.0))
        .children(render_blocks(tokens, &blocks, 0, &media))
        .into_any_element()
}

pub fn html_to_markdown(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let chars: Vec<char> = source.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == '<' {
            let Some(relative_end) = chars[index + 1..].iter().position(|c| *c == '>') else {
                index += 1;
                continue;
            };
            let end = index + 1 + relative_end;
            let tag: String = chars[index + 1..end].iter().collect();
            let lower = tag.to_lowercase();
            let name = lower
                .trim_start_matches('/')
                .split_whitespace()
                .next()
                .unwrap_or("");
            if lower.starts_with("/p")
                || lower.starts_with("/div")
                || lower.starts_with("/h")
                || lower.starts_with("/tr")
                || lower.starts_with("/blockquote")
            {
                out.push_str("\n\n");
            } else if lower.starts_with("li") && !lower.starts_with("/li") {
                out.push_str("\n- ");
            } else if lower.starts_with("br") {
                out.push('\n');
            } else if name == "img" {
                if let Some(src) = html_attr(&tag, "src") {
                    let alt = html_attr(&tag, "alt").unwrap_or_default();
                    out.push_str(&format!("\n![{alt}]({src})\n"));
                }
            } else if name == "iframe"
                && let Some(src) = html_attr(&tag, "src")
            {
                out.push_str(&format!(
                    "\n[{}]({src})\n",
                    crate::services::i18n::t("markdown.video")
                ));
            }
            index = end + 1;
        } else {
            out.push(chars[index]);
            index += 1;
        }
    }
    out.replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}
