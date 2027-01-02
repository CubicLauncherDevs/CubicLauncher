use std::ops::Range;

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, DispatchPhase, Element, ElementId,
    ElementInputHandler, Entity, EntityInputHandler, FocusHandle, Focusable, Font, GlobalElementId,
    Hsla, InteractiveElement, IntoElement, KeyBinding, LayoutId, LongPressEvent, MouseButton,
    MouseDownEvent, MouseExitEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, ParentElement, Pixels,
    Point, Render, SharedString, Style, Styled, TextRun, TouchPhase, UTF16Selection, Window,
    actions, div, fill, point, px, relative, size,
};

use crate::callbacks::*;
use crate::components::input::word_range_at;
use crate::theme::Tokens;

actions!(
    cubic_text_area,
    [
        Backspace,
        Delete,
        Left,
        Right,
        SelectLeft,
        SelectRight,
        SelectAll,
        Home,
        End,
        Enter,
        Paste,
        Cut,
        Copy,
    ]
);

pub fn register_key_bindings(cx: &mut App) {
    let context = Some("CubicTextArea");
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, context),
        KeyBinding::new("delete", Delete, context),
        KeyBinding::new("left", Left, context),
        KeyBinding::new("right", Right, context),
        KeyBinding::new("shift-left", SelectLeft, context),
        KeyBinding::new("shift-right", SelectRight, context),
        KeyBinding::new("cmd-a", SelectAll, context),
        KeyBinding::new("ctrl-a", SelectAll, context),
        KeyBinding::new("cmd-v", Paste, context),
        KeyBinding::new("ctrl-v", Paste, context),
        KeyBinding::new("cmd-c", Copy, context),
        KeyBinding::new("ctrl-c", Copy, context),
        KeyBinding::new("cmd-x", Cut, context),
        KeyBinding::new("ctrl-x", Cut, context),
        KeyBinding::new("home", Home, context),
        KeyBinding::new("end", End, context),
        KeyBinding::new("enter", Enter, context),
    ]);
}

pub struct TextArea {
    id: SharedString,
    focus_handle: FocusHandle,
    content: SharedString,
    placeholder: SharedString,
    cursor: usize,
    selection_start: usize,
    selection_end: usize,
    marked_range: Option<Range<usize>>,
    last_lines: Vec<gpui::WrappedLine>,
    last_bounds: Option<Bounds<Pixels>>,
    last_display_text: SharedString,
    last_line_height: Pixels,
    is_selecting: bool,
    height: f32,
    scroll_y: Pixels,
    content_height: f32,
    resizing: bool,
    resize_start_y: Pixels,
    resize_start_height: f32,
    read_only: bool,
    tokens: Tokens,
    on_change: Option<BoxRefCallback<str>>,
}

impl TextArea {
    pub fn new(
        cx: &mut Context<Self>,
        tokens: Tokens,
        id: impl Into<SharedString>,
        placeholder: impl Into<SharedString>,
        value: impl Into<SharedString>,
    ) -> Self {
        let content = value.into();
        let end = content.len();
        Self {
            id: id.into(),
            focus_handle: cx.focus_handle(),
            content,
            placeholder: placeholder.into(),
            cursor: end,
            selection_start: end,
            selection_end: end,
            marked_range: None,
            last_lines: Vec::new(),
            last_bounds: None,
            last_display_text: SharedString::default(),
            // window.line_height() en un evento devuelve el default de la
            // raíz, no el del div (17px): el mapeo click→índice debe usar el
            // alto con el que se pintó, guardado en el prepaint.
            last_line_height: px(17.0),
            is_selecting: false,
            height: 60.0,
            scroll_y: px(0.0),
            content_height: 0.0,
            resizing: false,
            resize_start_y: px(0.0),
            resize_start_height: 60.0,
            read_only: false,
            tokens,
            on_change: None,
        }
    }

    pub fn height(mut self, height: f32) -> Self {
        let height = height.clamp(60.0, 400.0);
        self.height = height;
        self.resize_start_height = height;
        self
    }

    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    pub fn on_change(mut self, handler: impl Fn(&str, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Box::new(handler));
        self
    }

    pub fn value(&self) -> &str {
        &self.content
    }

    pub fn set_value(&mut self, value: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.content = value.into();
        let end = self.content.len();
        self.cursor = end;
        self.selection_start = end;
        self.selection_end = end;
        self.scroll_y = px(0.0);
        cx.notify();
    }

    pub fn set_placeholder(
        &mut self,
        placeholder: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) {
        let placeholder = placeholder.into();
        if self.placeholder != placeholder {
            self.placeholder = placeholder;
            cx.notify();
        }
    }

    fn emit_change(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(handler) = self.on_change.as_ref() {
            handler(&self.content, window, cx);
        }
    }

    fn selection_range(&self) -> Range<usize> {
        self.selection_start.min(self.selection_end)..self.selection_start.max(self.selection_end)
    }

    fn set_cursor(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        let offset = offset.min(self.content.len());
        self.cursor = offset;
        self.selection_start = offset;
        self.selection_end = offset;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn select_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        let offset = offset.min(self.content.len());
        self.cursor = offset;
        self.selection_end = offset;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn select_all_text(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.selection_start = 0;
        self.selection_end = self.content.len();
        self.cursor = self.content.len();
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn select_word_at(&mut self, index: usize, window: &Window, cx: &mut Context<Self>) {
        let range = word_range_at(&self.content, index);
        if range.is_empty() {
            self.set_cursor(range.start, window, cx);
            return;
        }
        // El borde más cercano queda activo (cursor/selection_end): al
        // arrastrar, la selección crece desde ahí.
        if index.saturating_sub(range.start) <= range.end.saturating_sub(index) {
            self.selection_start = range.end;
            self.selection_end = range.start;
            self.cursor = range.start;
        } else {
            self.selection_start = range.start;
            self.selection_end = range.end;
            self.cursor = range.end;
        }
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn index_for_mouse_position(&self, position: Point<Pixels>) -> usize {
        if self.content.is_empty() {
            return 0;
        }
        let (Some(bounds), lines) = (&self.last_bounds, &self.last_lines) else {
            return self.cursor;
        };
        if lines.is_empty() || self.last_display_text != self.content {
            return self.cursor;
        }
        let line_height = self.last_line_height;
        let local_x = (position.x - bounds.left()).max(px(0.0));
        let local_y = f32::from(position.y - bounds.top() + self.scroll_y);
        let mut y = 0.0f32;
        let mut offset = 0usize;
        for (index, line) in lines.iter().enumerate() {
            let height = f32::from(line.size(line_height).height);
            if local_y < y + height || index + 1 == lines.len() {
                let rel_y = (local_y - y).max(0.0);
                let local =
                    match line.closest_index_for_position(point(local_x, px(rel_y)), line_height) {
                        Ok(ix) | Err(ix) => ix,
                    };
                return (offset + local).min(self.content.len());
            }
            offset += line.len() + 1;
            y += height;
        }
        self.content.len()
    }

    fn content_position(&self, index: usize) -> Option<Point<Pixels>> {
        let line_height = self.last_line_height;
        let mut y = px(0.0);
        let mut offset = 0usize;
        for (line_index, line) in self.last_lines.iter().enumerate() {
            let end = offset + line.len();
            if index <= end || line_index + 1 == self.last_lines.len() {
                let local = index.saturating_sub(offset).min(line.len());
                let pos = line.position_for_index(local, line_height)?;
                return Some(point(pos.x, y + pos.y));
            }
            offset = end + 1;
            y += line.size(line_height).height;
        }
        None
    }

    fn previous_boundary(&self, offset: usize) -> usize {
        self.content[..offset.min(self.content.len())]
            .char_indices()
            .next_back()
            .map(|(idx, _)| idx)
            .unwrap_or(0)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        let offset = offset.min(self.content.len());
        self.content[offset..]
            .char_indices()
            .nth(1)
            .map(|(idx, _)| offset + idx)
            .unwrap_or(self.content.len())
    }

    fn line_bounds_at(&self, offset: usize) -> (usize, usize) {
        let start = self.content[..offset.min(self.content.len())]
            .rfind('\n')
            .map(|idx| idx + 1)
            .unwrap_or(0);
        let end = self.content[offset.min(self.content.len())..]
            .find('\n')
            .map(|idx| offset + idx)
            .unwrap_or(self.content.len());
        (start, end)
    }

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        let range = self.selection_range();
        if range.is_empty() {
            let prev = if self.cursor == 0 {
                0
            } else {
                self.previous_boundary(self.cursor)
            };
            if prev == self.cursor {
                window.play_system_bell();
                return;
            }
            self.selection_start = prev;
            self.selection_end = self.cursor;
        }
        self.replace_text_in_range(None, "", window, cx);
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        let range = self.selection_range();
        if range.is_empty() {
            let next = self.next_boundary(self.cursor);
            if next == self.cursor {
                window.play_system_bell();
                return;
            }
            self.selection_start = self.cursor;
            self.selection_end = next;
        }
        self.replace_text_in_range(None, "", window, cx);
    }

    fn left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        let range = self.selection_range();
        let target = if range.is_empty() {
            self.previous_boundary(self.cursor)
        } else {
            range.start
        };
        self.set_cursor(target, window, cx);
    }

    fn right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<Self>) {
        let range = self.selection_range();
        let target = if range.is_empty() {
            self.next_boundary(self.cursor)
        } else {
            range.end
        };
        self.set_cursor(target, window, cx);
    }

    fn select_left(&mut self, _: &SelectLeft, window: &mut Window, cx: &mut Context<Self>) {
        let target = self.previous_boundary(self.cursor);
        self.select_to(target, window, cx);
    }

    fn select_right(&mut self, _: &SelectRight, window: &mut Window, cx: &mut Context<Self>) {
        let target = self.next_boundary(self.cursor);
        self.select_to(target, window, cx);
    }

    fn select_all(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<Self>) {
        self.select_all_text(window, cx);
    }

    fn home(&mut self, _: &Home, window: &mut Window, cx: &mut Context<Self>) {
        let (start, _) = self.line_bounds_at(self.cursor);
        self.set_cursor(start, window, cx);
    }

    fn end(&mut self, _: &End, window: &mut Window, cx: &mut Context<Self>) {
        let (_, end) = self.line_bounds_at(self.cursor);
        self.set_cursor(end, window, cx);
    }

    fn enter(&mut self, _: &Enter, window: &mut Window, cx: &mut Context<Self>) {
        self.replace_text_in_range(None, "\n", window, cx);
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.replace_text_in_range(None, &text.replace('\r', ""), window, cx);
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        let range = self.selection_range();
        if !range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(self.content[range].to_string()));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        let range = self.selection_range();
        if !range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(self.content[range].to_string()));
            self.replace_text_in_range(None, "", window, cx);
        }
    }

    fn offset_to_utf16(&self, offset: usize) -> usize {
        self.content[..offset.min(self.content.len())]
            .encode_utf16()
            .count()
    }

    fn offset_from_utf16(&self, offset: usize) -> usize {
        let mut utf16 = 0;
        for (byte_idx, ch) in self.content.char_indices() {
            if utf16 >= offset {
                return byte_idx;
            }
            utf16 += ch.len_utf16();
        }
        self.content.len()
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }

    fn range_from_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(range.start)..self.offset_from_utf16(range.end)
    }
}

impl EntityInputHandler for TextArea {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range_utf16);
        let start = range.start.min(self.content.len());
        let end = range.end.min(self.content.len());
        let start = floor_boundary(&self.content, start);
        let end = ceil_boundary(&self.content, end);
        actual_range.replace(self.range_to_utf16(&(start..end)));
        Some(self.content[start..end].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.range_to_utf16(&self.selection_range()),
            reversed: self.selection_end < self.selection_start,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = self.range_from_utf16(&range_utf16);
        self.selection_start = range.start;
        self.selection_end = range.end;
        self.cursor = range.end;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn text_length_utf16(
        &mut self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.content.encode_utf16().count())
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.marked_range
            .as_ref()
            .map(|range| self.range_to_utf16(range))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marked_range = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.read_only {
            return;
        }
        let range = range_utf16
            .as_ref()
            .map(|range| self.range_from_utf16(range))
            .or(self.marked_range.clone())
            .unwrap_or_else(|| self.selection_range());
        let start = range.start.min(self.content.len());
        let end = range.end.min(self.content.len());
        self.content = format!(
            "{}{}{}",
            &self.content[..start],
            new_text,
            &self.content[end..]
        )
        .into();
        let cursor = start + new_text.len();
        self.cursor = cursor;
        self.selection_start = cursor;
        self.selection_end = cursor;
        self.marked_range = None;
        window.notify_text_input_changed(&self.focus_handle);
        window.notify_text_selection_changed(&self.focus_handle);
        self.emit_change(window, cx);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.read_only {
            return;
        }
        let range = range_utf16
            .as_ref()
            .map(|range| self.range_from_utf16(range))
            .or(self.marked_range.clone())
            .unwrap_or_else(|| self.selection_range());
        let start = range.start.min(self.content.len());
        let end = range.end.min(self.content.len());
        self.content = format!(
            "{}{}{}",
            &self.content[..start],
            new_text,
            &self.content[end..]
        )
        .into();
        self.marked_range = if new_text.is_empty() {
            None
        } else {
            Some(start..start + new_text.len())
        };
        let cursor = new_selected_range_utf16
            .map(|selected| start + self.offset_from_utf16(selected.end))
            .unwrap_or(start + new_text.len());
        self.cursor = cursor;
        self.selection_start = cursor;
        self.selection_end = cursor;
        window.notify_text_input_changed(&self.focus_handle);
        window.notify_text_selection_changed(&self.focus_handle);
        self.emit_change(window, cx);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        if self.last_lines.is_empty() || self.last_display_text != self.content {
            return None;
        }
        let range = self.range_from_utf16(&range_utf16);
        let start = self.content_position(range.start)?;
        let end = self.content_position(range.end)?;
        Some(Bounds::from_corners(
            point(
                bounds.left() + start.x,
                bounds.top() + start.y - self.scroll_y,
            ),
            point(bounds.left() + end.x, bounds.top() + end.y - self.scroll_y),
        ))
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let index = self.index_for_mouse_position(point);
        Some(self.offset_to_utf16(index))
    }
}

struct TextAreaElement {
    area: Entity<TextArea>,
    font: Font,
    placeholder_color: Hsla,
    cursor_color: Hsla,
    selection_color: Hsla,
}

struct PrepaintState {
    lines: Vec<gpui::WrappedLine>,
    display_text: SharedString,
    cursor: Option<PaintQuad>,
    selection: Vec<PaintQuad>,
    scroll_y: Pixels,
}

impl Element for TextAreaElement {
    type RequestLayoutState = ();
    type PrepaintState = PrepaintState;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.0).into();
        style.size.height = relative(1.0).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let (content, content_is_empty, placeholder, selection, cursor_offset, current_scroll) = {
            let area = self.area.read(cx);
            let content = area.content.clone();
            let content_is_empty = content.is_empty();
            (
                content,
                content_is_empty,
                area.placeholder.clone(),
                area.selection_range(),
                area.cursor,
                area.scroll_y,
            )
        };
        let style = window.text_style();
        let font_size = style.font_size.to_pixels(window.rem_size());
        let (display_text, text_color) = if content_is_empty {
            let placeholder = crate::services::i18n::translate_text(&placeholder)
                .map(SharedString::from)
                .unwrap_or(placeholder);
            (placeholder, self.placeholder_color)
        } else {
            (content, style.color)
        };
        let display_text_stored = display_text.clone();
        let run = TextRun {
            len: display_text.len(),
            font: self.font.clone(),
            color: text_color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let lines = window
            .text_system()
            .shape_text(
                display_text,
                font_size,
                &[run],
                Some(bounds.size.width.max(px(1.0))),
                None,
            )
            .unwrap_or_default();
        let line_height = window.line_height();

        let mut line_starts = Vec::new();
        let mut offset = 0;
        for line in &lines {
            line_starts.push(offset);
            offset += line.len() + 1;
        }
        let line_heights: Vec<f32> = lines
            .iter()
            .map(|line| f32::from(line.size(line_height).height))
            .collect();
        let total_height = line_heights.iter().sum::<f32>();
        let locate = |index: usize| -> Option<Point<Pixels>> {
            for (line_index, line) in lines.iter().enumerate() {
                let start = line_starts[line_index];
                let end = start + line.len();
                if index <= end || line_index + 1 == lines.len() {
                    let local = index.saturating_sub(start).min(line.len());
                    let position = line.position_for_index(local, line_height)?;
                    let y: f32 = line_heights[..line_index].iter().sum();
                    return Some(point(position.x, px(y) + position.y));
                }
            }
            None
        };

        let max_scroll = (total_height - f32::from(bounds.size.height)).max(0.0);
        let cursor_content = locate(cursor_offset);
        let mut scroll = f32::from(current_scroll).clamp(0.0, max_scroll);
        if let Some(cursor_pos) = cursor_content {
            let cursor_top = f32::from(cursor_pos.y);
            let cursor_bottom = cursor_top + f32::from(line_height);
            if cursor_top < scroll {
                scroll = cursor_top.max(0.0);
            } else if cursor_bottom > scroll + f32::from(bounds.size.height) {
                scroll = (cursor_bottom - f32::from(bounds.size.height)).max(0.0);
            }
            scroll = scroll.clamp(0.0, max_scroll);
        }
        let scroll_y = px(scroll);
        let changed = self.area.update(cx, |area, _cx| {
            let changed = area.content_height != total_height
                || area.scroll_y != scroll_y
                || area.last_line_height != line_height;
            area.content_height = total_height;
            area.scroll_y = scroll_y;
            area.last_line_height = line_height;
            changed
        });
        if changed {
            cx.notify(window.current_view());
        }

        // Un quad por renglón visual tocado: las líneas del medio quedan
        // enteras y la primera/última cortan en el borde de la selección.
        // Un solo rectángulo cubría un bloque entre ambos puntos.
        let mut selection_quads = Vec::new();
        if !selection.is_empty() {
            let mut y_before = px(0.0);
            for (line_index, line) in lines.iter().enumerate() {
                let line_start = line_starts[line_index];
                let line_end = line_start + line.len();
                let lo = selection.start.max(line_start);
                let hi = selection.end.min(line_end);
                if lo < hi {
                    for range in subline_ranges(line) {
                        let seg_lo = lo.max(line_start + range.start);
                        let seg_hi = hi.min(line_start + range.end);
                        if seg_lo >= seg_hi {
                            continue;
                        }
                        let Some(start_pos) =
                            line.position_for_index(seg_lo - line_start, line_height)
                        else {
                            continue;
                        };
                        let end_pos = line.position_for_index(seg_hi - line_start, line_height);
                        // position_for_index salta de renglón en el borde:
                        // ahí el tramo llega hasta el final del renglón.
                        let end_x = match end_pos {
                            Some(pos) if pos.y <= start_pos.y => pos.x,
                            _ => bounds.size.width,
                        };
                        selection_quads.push(fill(
                            Bounds::new(
                                point(
                                    bounds.left() + start_pos.x,
                                    bounds.top() + y_before + start_pos.y - scroll_y,
                                ),
                                size((end_x - start_pos.x).max(px(2.0)), line_height),
                            ),
                            self.selection_color,
                        ));
                    }
                }
                y_before += line.size(line_height).height;
            }
        }

        let cursor = if content_is_empty {
            Some(fill(
                Bounds::new(
                    point(bounds.left(), bounds.top() - scroll_y),
                    size(px(2.0), line_height),
                ),
                self.cursor_color,
            ))
        } else if let Some(pos) = cursor_content {
            Some(fill(
                Bounds::new(
                    point(bounds.left() + pos.x, bounds.top() + pos.y - scroll_y),
                    size(px(2.0), line_height),
                ),
                self.cursor_color,
            ))
        } else {
            None
        };

        PrepaintState {
            lines: lines.into_iter().collect(),
            display_text: display_text_stored,
            cursor,
            selection: selection_quads,
            scroll_y,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let focus_handle = self.area.read(cx).focus_handle.clone();
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.area.clone()),
            cx,
        );
        // Long-press táctil: selecciona la palabra y el arrastre posterior
        // extiende la selección desde arriba del dedo, como en un celular.
        let hit_bounds = Bounds::new(
            point(bounds.left() - px(10.0), bounds.top() - px(8.0)),
            size(bounds.size.width + px(20.0), bounds.size.height + px(16.0)),
        );
        let area_entity = self.area.clone();
        window.on_mouse_event(move |event: &LongPressEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble {
                return;
            }
            match event.phase {
                TouchPhase::Started if hit_bounds.contains(&event.start_position) => {
                    area_entity.update(cx, |this, cx| {
                        this.resizing = false;
                        this.is_selecting = true;
                        window.focus(&this.focus_handle, cx);
                        if !this.read_only {
                            window.request_virtual_keyboard();
                        }
                        let index = this.index_for_mouse_position(event.start_position);
                        this.select_word_at(index, window, cx);
                    });
                    window.capture_long_press(&area_entity);
                    window.prevent_default();
                }
                TouchPhase::Moved if window.has_long_press_capture(&area_entity) => {
                    area_entity.update(cx, |this, cx| {
                        if this.is_selecting {
                            let position =
                                point(event.position.x, event.position.y - this.last_line_height);
                            let index = this.index_for_mouse_position(position);
                            this.select_to(index, window, cx);
                        }
                    });
                }
                TouchPhase::Ended | TouchPhase::Cancelled
                    if window.has_long_press_capture(&area_entity) =>
                {
                    area_entity.update(cx, |this, _cx| this.is_selecting = false);
                }
                _ => {}
            }
        });
        // Arrastrar fuera del área (selección o resize): los listeners del
        // div solo reciben eventos con hover; estos de ventana siguen hasta
        // soltar en cualquier lado. Se registran siempre: si recién se
        // registraran al empezar el drag, el primer movimiento ya salió del
        // handle (está en el borde) antes del próximo paint.
        let area_entity = self.area.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble {
                area_entity.update(cx, |this, cx| {
                    if this.resizing {
                        let delta = f32::from(event.position.y - this.resize_start_y);
                        this.height = (this.resize_start_height + delta).clamp(60.0, 400.0);
                        cx.notify();
                    } else if this.is_selecting {
                        let index = this.index_for_mouse_position(event.position);
                        this.select_to(index, window, cx);
                    }
                });
            }
        });
        let area_entity = self.area.clone();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, _window, cx| {
            if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                area_entity.update(cx, |this, _cx| {
                    this.is_selecting = false;
                    this.resizing = false;
                });
            }
        });
        let area_entity = self.area.clone();
        window.on_mouse_event(move |_: &MouseExitEvent, phase, _window, cx| {
            if phase == DispatchPhase::Bubble {
                area_entity.update(cx, |this, _cx| {
                    this.is_selecting = false;
                    this.resizing = false;
                });
            }
        });
        let line_height = window.line_height();
        let scroll_y = prepaint.scroll_y;
        window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
            let mut y = bounds.top() - scroll_y;
            for line in &prepaint.lines {
                let height = line.size(line_height).height;
                let _ = line.paint(
                    point(bounds.left(), y),
                    line_height,
                    gpui::TextAlign::Left,
                    Some(bounds),
                    window,
                    cx,
                );
                y += height;
            }
            for quad in prepaint.selection.drain(..) {
                window.paint_quad(quad);
            }
            if focus_handle.is_focused(window)
                && let Some(cursor) = prepaint.cursor.take()
            {
                window.paint_quad(cursor);
            }
        });
        self.area.update(cx, |area, _cx| {
            area.last_lines = std::mem::take(&mut prepaint.lines);
            area.last_bounds = Some(bounds);
            area.last_display_text = prepaint.display_text.clone();
        });
    }
}

impl Render for TextArea {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = &self.tokens;
        let focus_handle = self.focus_handle.clone();
        let placeholder_color = tokens.text_muted;
        let cursor_color = tokens.accent;
        let selection_color = tokens.accent_rgb.with_alpha(0.3);
        let height = px(self.height);
        div()
            .id(self.id.clone())
            .relative()
            .key_context("CubicTextArea")
            .track_focus(&focus_handle)
            .flex()
            .flex_col()
            .cursor(CursorStyle::IBeam)
            .w_full()
            .h(height)
            .min_w(px(0.0))
            .px(px(10.0))
            .py(px(8.0))
            .rounded(tokens.radius_sm)
            .border_1()
            .border_color(tokens.border)
            .bg(tokens.bg_input)
            .shadow(vec![tokens.shadow_inset.to_box_shadow()])
            .overflow_hidden()
            .text_size(px(11.9))
            .text_color(tokens.text_primary)
            .font(tokens.mono_font())
            .line_height(px(17.0))
            .on_scroll(cx.listener(|this, event: &gpui::ScrollEvent, _window, cx| {
                let delta = match event.delta {
                    gpui::ScrollDelta::Pixels(delta) => f32::from(delta.y),
                    gpui::ScrollDelta::Lines(delta) => delta.y * 17.0,
                };
                let max_scroll = (this.content_height - this.height).max(0.0);
                let next = (f32::from(this.scroll_y) - delta).clamp(0.0, max_scroll);
                this.scroll_y = px(next);
                cx.notify();
            }))
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .on_action(cx.listener(Self::enter))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::copy))
            // El hitbox del div incluye padding y borde: clickear dentro no
            // blurea, clickear afuera sí (GPUI no blurea zona no-focuseable).
            .on_mouse_down_out(|_, window, cx| window.blur(cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.resizing = false;
                    this.is_selecting = true;
                    window.focus(&this.focus_handle, cx);
                    if !this.read_only {
                        window.request_virtual_keyboard();
                    }
                    let index = this.index_for_mouse_position(event.position);
                    if event.modifiers.shift {
                        this.select_to(index, window, cx);
                    } else if event.click_count >= 3 {
                        this.select_all_text(window, cx);
                    } else if event.click_count == 2 {
                        // Doble click (o doble tap): palabra completa.
                        this.select_word_at(index, window, cx);
                    } else {
                        this.set_cursor(index, window, cx);
                    }
                }),
            )
            .on_mouse_move(
                cx.listener(|this, event: &gpui::MouseMoveEvent, window, cx| {
                    if this.resizing {
                        let delta = f32::from(event.position.y - this.resize_start_y);
                        this.height = (this.resize_start_height + delta).clamp(60.0, 400.0);
                        cx.notify();
                    } else if this.is_selecting {
                        let index = this.index_for_mouse_position(event.position);
                        this.select_to(index, window, cx);
                    }
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _event: &gpui::MouseUpEvent, _window, _cx| {
                    this.is_selecting = false;
                    this.resizing = false;
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _event: &gpui::MouseUpEvent, _window, _cx| {
                    this.is_selecting = false;
                    this.resizing = false;
                }),
            )
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .child(TextAreaElement {
                        area: cx.entity(),
                        font: tokens.mono_font(),
                        placeholder_color,
                        cursor_color,
                        selection_color,
                    }),
            )
            .child(
                div()
                    .id(SharedString::from(format!("{}-resize", self.id)))
                    .absolute()
                    .right(px(2.0))
                    .bottom(px(2.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(12.0))
                    .cursor_nwse_resize()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, event: &MouseDownEvent, _window, cx| {
                            cx.stop_propagation();
                            this.is_selecting = false;
                            this.resizing = true;
                            this.resize_start_y = event.position.y;
                            this.resize_start_height = this.height;
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .text_size(px(9.0))
                            .text_color(tokens.text_muted)
                            .opacity(0.6)
                            .child("◢"),
                    ),
            )
    }
}

/// Rangos en bytes de cada renglón visual (línea lógica partida por wrap).
fn subline_ranges(line: &gpui::WrappedLine) -> Vec<Range<usize>> {
    let mut cuts = vec![0usize];
    let runs = line.runs();
    for boundary in line.wrap_boundaries() {
        let Some(run) = runs.get(boundary.run_ix) else {
            continue;
        };
        // El glyph tras el último del renglón abre el siguiente.
        let next = run
            .glyphs
            .get(boundary.glyph_ix + 1)
            .map(|glyph| glyph.index)
            .or_else(|| {
                runs.get(boundary.run_ix + 1)
                    .and_then(|run| run.glyphs.first())
                    .map(|glyph| glyph.index)
            });
        if let Some(next) = next
            && next > *cuts.last().unwrap()
            && next < line.len()
        {
            cuts.push(next);
        }
    }
    cuts.push(line.len());
    cuts.windows(2).map(|pair| pair[0]..pair[1]).collect()
}

fn floor_boundary(text: &str, mut index: usize) -> usize {
    while index > 0 && !text.is_char_boundary(index) {
        index -= 1;
    }
    index
}

fn ceil_boundary(text: &str, mut index: usize) -> usize {
    while index < text.len() && !text.is_char_boundary(index) {
        index += 1;
    }
    index
}

impl Focusable for TextArea {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}
