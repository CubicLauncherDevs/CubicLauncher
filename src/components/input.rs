use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Bounds, ClipboardItem, Context, CursorStyle, DispatchPhase, Element,
    ElementId, ElementInputHandler, Entity, EntityInputHandler, FocusHandle, Focusable, Font,
    GlobalElementId, Hsla, InteractiveElement, IntoElement, KeyBinding, LayoutId, LongPressEvent,
    MouseButton, MouseDownEvent, MouseExitEvent, MouseMoveEvent, MouseUpEvent, PaintQuad,
    ParentElement, Pixels, Point, Render, ShapedLine, SharedString, StatefulInteractiveElement,
    Style, Styled, TextRun, TouchPhase, UTF16Selection, UnderlineStyle, Window, actions, canvas,
    div, fill, point, px, relative, size, svg,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::callbacks::*;
use crate::theme::Tokens;

actions!(
    cubic_text_input,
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
        ShowCharacterPalette,
        Paste,
        Cut,
        Copy,
    ]
);

pub fn register_key_bindings(cx: &mut App) {
    let context = Some("CubicTextInput");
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
        KeyBinding::new("ctrl-cmd-space", ShowCharacterPalette, context),
    ]);
}

/// Rango de la palabra que toca `index`; si el índice cae sobre un espacio o
/// signo pegado a una palabra, la selecciona a esa.
pub(crate) fn word_range_at(text: &str, index: usize) -> Range<usize> {
    fn is_word(c: char) -> bool {
        c.is_alphanumeric() || c == '_'
    }
    let index = index.min(text.len());
    let mut start = index;
    let mut end = index;
    if let Some(prev) = text[..index].chars().next_back()
        && is_word(prev)
    {
        start = index - prev.len_utf8();
        while start > 0 {
            let prev = text[..start].chars().next_back().unwrap();
            if !is_word(prev) {
                break;
            }
            start -= prev.len_utf8();
        }
    }
    if start == index
        && let Some(next) = text[index..].chars().next()
        && is_word(next)
    {
        end = index + next.len_utf8();
        while end < text.len() {
            let next = text[end..].chars().next().unwrap();
            if !is_word(next) {
                break;
            }
            end += next.len_utf8();
        }
        return index..end;
    }
    while end < text.len() {
        let next = text[end..].chars().next().unwrap();
        if !is_word(next) {
            break;
        }
        end += next.len_utf8();
    }
    start..end
}

pub struct TextInput {
    id: SharedString,
    focus_handle: FocusHandle,
    content: SharedString,
    placeholder: SharedString,
    selected_range: Range<usize>,
    selection_reversed: bool,
    marked_range: Option<Range<usize>>,
    last_layout: Option<ShapedLine>,
    last_bounds: Option<Bounds<Pixels>>,
    is_selecting: bool,
    tokens: Tokens,
    disabled: bool,
    error: bool,
    scroll_x: Pixels,
    bare: bool,
    align: InputAlign,
    small: bool,
    dense: bool,
    mono: bool,
    masked: bool,
    on_change: Option<BoxRefCallback<str>>,
}

impl TextInput {
    pub fn new(
        cx: &mut Context<Self>,
        tokens: Tokens,
        id: impl Into<SharedString>,
        placeholder: impl Into<SharedString>,
        value: impl Into<SharedString>,
    ) -> Self {
        Self {
            id: id.into(),
            focus_handle: cx.focus_handle(),
            content: value.into(),
            placeholder: placeholder.into(),
            selected_range: 0..0,
            selection_reversed: false,
            marked_range: None,
            last_layout: None,
            last_bounds: None,
            is_selecting: false,
            tokens,
            disabled: false,
            error: false,
            scroll_x: px(0.0),
            bare: false,
            align: InputAlign::Left,
            small: false,
            dense: false,
            mono: false,
            masked: false,
            on_change: None,
        }
    }

    pub fn masked(mut self) -> Self {
        self.masked = true;
        self
    }

    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }

    pub fn small(mut self) -> Self {
        self.bare = true;
        self.small = true;
        self
    }

    pub fn dense(mut self) -> Self {
        self.dense = true;
        self
    }

    pub fn mono(mut self) -> Self {
        self.mono = true;
        self
    }

    pub fn align_center(mut self) -> Self {
        self.align = InputAlign::Center;
        self
    }

    pub fn align_right(mut self) -> Self {
        self.align = InputAlign::Right;
        self
    }

    pub fn on_change(mut self, handler: impl Fn(&str, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Box::new(handler));
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn error(mut self, error: bool) -> Self {
        self.error = error;
        self
    }

    pub fn value(&self) -> &str {
        &self.content
    }

    pub fn set_value(&mut self, value: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.content = value.into();
        let end = self.content.len();
        self.selected_range = end..end;
        self.selection_reversed = false;
        self.marked_range = None;
        cx.notify();
    }

    pub fn set_disabled(&mut self, disabled: bool, cx: &mut Context<Self>) {
        if self.disabled != disabled {
            self.disabled = disabled;
            if disabled {
                self.is_selecting = false;
            }
            cx.notify();
        }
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

    fn display_text(&self) -> SharedString {
        if self.masked && !self.content.is_empty() {
            "*".repeat(self.content.len()).into()
        } else {
            self.content.clone()
        }
    }

    fn left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.previous_boundary(self.cursor_offset()), window, cx);
        } else {
            self.move_to(self.selected_range.start, window, cx)
        }
    }

    fn right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.next_boundary(self.selected_range.end), window, cx);
        } else {
            self.move_to(self.selected_range.end, window, cx)
        }
    }

    fn select_left(&mut self, _: &SelectLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.previous_boundary(self.cursor_offset()), window, cx);
    }

    fn select_right(&mut self, _: &SelectRight, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.next_boundary(self.cursor_offset()), window, cx);
    }

    fn select_all(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<Self>) {
        self.select_all_text(window, cx);
    }

    fn select_all_text(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.move_to(0, window, cx);
        self.select_to(self.content.len(), window, cx)
    }

    fn select_word_at(&mut self, index: usize, window: &Window, cx: &mut Context<Self>) {
        let range = word_range_at(&self.content, index);
        if range.is_empty() {
            self.move_to(range.start, window, cx);
            return;
        }
        // El borde más cercano queda como extremo activo: al arrastrar, la
        // selección crece desde ahí como en un campo de texto de celular.
        self.selection_reversed =
            index.saturating_sub(range.start) <= range.end.saturating_sub(index);
        self.selected_range = range;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify()
    }

    fn home(&mut self, _: &Home, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, window, cx);
    }

    fn end(&mut self, _: &End, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.content.len(), window, cx);
    }

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let prev = self.previous_boundary(self.cursor_offset());
            if self.cursor_offset() == prev {
                window.play_system_bell();
                return;
            }
            self.select_to(prev, window, cx)
        }
        self.replace_text_in_range(None, "", window, cx)
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let next = self.next_boundary(self.cursor_offset());
            if self.cursor_offset() == next {
                window.play_system_bell();
                return;
            }
            self.select_to(next, window, cx)
        }
        self.replace_text_in_range(None, "", window, cx)
    }

    fn show_character_palette(
        &mut self,
        _: &ShowCharacterPalette,
        window: &mut Window,
        _: &mut Context<Self>,
    ) {
        window.show_character_palette();
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.replace_text_in_range(None, &text.replace('\n', " "), window, cx);
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
            self.replace_text_in_range(None, "", window, cx)
        }
    }

    fn move_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        self.selected_range = offset..offset;
        self.selection_reversed = false;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify()
    }

    fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selected_range.start
        } else {
            self.selected_range.end
        }
    }

    fn align_offset(&self, line: &ShapedLine, width: Pixels) -> Pixels {
        if line.width() > width {
            return px(0.0);
        }
        match self.align {
            InputAlign::Left => px(0.0),
            InputAlign::Center => ((width - line.width()) / 2.0).max(px(0.0)),
            InputAlign::Right => (width - line.width()).max(px(0.0)),
        }
    }

    fn index_for_mouse_position(&self, position: Point<Pixels>) -> usize {
        if self.content.is_empty() {
            return 0;
        }
        let (Some(bounds), Some(line)) = (self.last_bounds.as_ref(), self.last_layout.as_ref())
        else {
            return self.cursor_offset();
        };
        if line.text != self.display_text() {
            return self.cursor_offset();
        }
        // Sin corte por Y: un toque en el padding superior/inferior también
        // ubica el caret por X. Mismo origen que el paint (alineado y
        // scrolleado); sin esto caía corrido en inputs con scroll o al centro.
        let align_offset = self.align_offset(line, bounds.size.width);
        line.closest_index_for_x(position.x - bounds.left() - align_offset + self.scroll_x)
    }

    fn select_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        if self.selection_reversed {
            self.selected_range.start = offset
        } else {
            self.selected_range.end = offset
        };
        if self.selected_range.end < self.selected_range.start {
            self.selection_reversed = !self.selection_reversed;
            self.selected_range = self.selected_range.end..self.selected_range.start;
        }
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify()
    }

    fn offset_from_utf16(&self, offset: usize) -> usize {
        let mut utf8_offset = 0;
        let mut utf16_count = 0;
        for ch in self.content.chars() {
            if utf16_count >= offset {
                break;
            }
            utf16_count += ch.len_utf16();
            utf8_offset += ch.len_utf8();
        }
        utf8_offset
    }

    fn offset_to_utf16(&self, offset: usize) -> usize {
        let mut utf16_offset = 0;
        let mut utf8_count = 0;
        for ch in self.content.chars() {
            if utf8_count >= offset {
                break;
            }
            utf8_count += ch.len_utf8();
            utf16_offset += ch.len_utf16();
        }
        utf16_offset
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }

    fn range_from_utf16(&self, range_utf16: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(range_utf16.start)..self.offset_from_utf16(range_utf16.end)
    }

    fn previous_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .rev()
            .find_map(|(idx, _)| (idx < offset).then_some(idx))
            .unwrap_or(0)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .find_map(|(idx, _)| (idx > offset).then_some(idx))
            .unwrap_or(self.content.len())
    }
}

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range_utf16);
        actual_range.replace(self.range_to_utf16(&range));
        Some(self.content[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.range_to_utf16(&self.selected_range),
            reversed: self.selection_reversed,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected_range = self.range_from_utf16(&range_utf16);
        self.selection_reversed = false;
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
        let range = range_utf16
            .as_ref()
            .map(|range_utf16| self.range_from_utf16(range_utf16))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());
        self.content =
            (self.content[0..range.start].to_owned() + new_text + &self.content[range.end..])
                .into();
        self.selected_range = range.start + new_text.len()..range.start + new_text.len();
        self.selection_reversed = false;
        self.marked_range.take();
        window.notify_text_input_changed(&self.focus_handle);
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
        let range = range_utf16
            .as_ref()
            .map(|range_utf16| self.range_from_utf16(range_utf16))
            .or(self.marked_range.clone())
            .unwrap_or(self.selected_range.clone());
        self.content =
            (self.content[0..range.start].to_owned() + new_text + &self.content[range.end..])
                .into();
        self.marked_range = if new_text.is_empty() {
            None
        } else {
            Some(range.start..range.start + new_text.len())
        };
        let insertion_start_utf16 = self.offset_to_utf16(range.start);
        let inserted_length_utf16 = new_text.encode_utf16().count();
        self.selected_range = new_selected_range_utf16
            .map(|selected| {
                self.range_from_utf16(
                    &(insertion_start_utf16 + selected.start.min(inserted_length_utf16)
                        ..insertion_start_utf16 + selected.end.min(inserted_length_utf16)),
                )
            })
            .unwrap_or_else(|| range.start + new_text.len()..range.start + new_text.len());
        self.selection_reversed = false;
        window.notify_text_input_changed(&self.focus_handle);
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
        let last_layout = self.last_layout.as_ref()?;
        if last_layout.text != self.display_text() {
            return None;
        }
        let range = self.range_from_utf16(&range_utf16);
        let align_offset = self.align_offset(last_layout, bounds.size.width);
        Some(Bounds::from_corners(
            point(
                bounds.left() + align_offset - self.scroll_x + last_layout.x_for_index(range.start),
                bounds.top(),
            ),
            point(
                bounds.left() + align_offset - self.scroll_x + last_layout.x_for_index(range.end),
                bounds.bottom(),
            ),
        ))
    }

    fn selection_bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        self.bounds_for_range(range_utf16, bounds, window, cx)
            .into_iter()
            .collect()
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let utf8_index = self.index_for_mouse_position(point);
        Some(self.offset_to_utf16(utf8_index.min(self.content.len())))
    }
}

struct TextElement {
    input: Entity<TextInput>,
    font: Font,
    align: InputAlign,
    padding_x: Pixels,
    padding_y: Pixels,
    placeholder_color: Hsla,
    selection_color: Hsla,
    cursor_color: Hsla,
}

#[derive(Clone, Copy)]
pub enum InputAlign {
    Left,
    Center,
    Right,
}

struct PrepaintState {
    line: Option<ShapedLine>,
    text_origin_x: Pixels,
    cursor: Option<PaintQuad>,
    selection: Option<PaintQuad>,
}

impl Element for TextElement {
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
        style.size.width = relative(1.).into();
        style.size.height = window.line_height().into();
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
        let (content, placeholder, selected_range, cursor, marked_range, current_scroll) = {
            let input = self.input.read(cx);
            (
                input.display_text(),
                input.placeholder.clone(),
                input.selected_range.clone(),
                input.cursor_offset(),
                input.marked_range.clone(),
                input.scroll_x,
            )
        };

        let style = window.text_style();

        let (display_text, text_color) = if content.is_empty() {
            let placeholder = crate::services::i18n::translate_text(&placeholder)
                .map(SharedString::from)
                .unwrap_or(placeholder);
            (placeholder, self.placeholder_color)
        } else {
            (content, style.color)
        };

        let run = TextRun {
            len: display_text.len(),
            font: self.font.clone(),
            color: text_color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let runs = if let Some(marked_range) = marked_range.as_ref() {
            vec![
                TextRun {
                    len: marked_range.start,
                    ..run.clone()
                },
                TextRun {
                    len: marked_range.end - marked_range.start,
                    underline: Some(UnderlineStyle {
                        color: Some(run.color),
                        thickness: px(1.0),
                        wavy: false,
                    }),
                    ..run.clone()
                },
                TextRun {
                    len: display_text.len() - marked_range.end,
                    ..run
                },
            ]
            .into_iter()
            .filter(|run| run.len > 0)
            .collect()
        } else {
            vec![run]
        };

        let font_size = style.font_size.to_pixels(window.rem_size());
        let line = window
            .text_system()
            .shape_line(display_text, font_size, &runs, None);

        let line_width = line.width();
        let max_scroll = (line_width - bounds.size.width).max(px(0.0));
        let mut scroll = current_scroll.clamp(px(0.0), max_scroll);
        let cursor_pos = line.x_for_index(cursor);
        if max_scroll > px(0.0) {
            let visible = bounds.size.width - px(4.0);
            if cursor_pos < scroll {
                scroll = cursor_pos;
            } else if cursor_pos > scroll + visible {
                scroll = cursor_pos - visible;
            }
            scroll = scroll.clamp(px(0.0), max_scroll);
        }
        let changed = self.input.update(cx, |input, _cx| {
            let changed = input.scroll_x != scroll;
            input.scroll_x = scroll;
            changed
        });
        if changed {
            cx.notify(window.current_view());
        }
        let align_offset = if max_scroll > px(0.0) {
            px(0.0)
        } else {
            match self.align {
                InputAlign::Left => px(0.0),
                InputAlign::Center => ((bounds.size.width - line_width) / 2.0).max(px(0.0)),
                InputAlign::Right => (bounds.size.width - line_width).max(px(0.0)),
            }
        };
        let text_origin_x = bounds.left() + align_offset - scroll;
        let (selection, cursor) = if selected_range.is_empty() {
            (
                None,
                Some(fill(
                    Bounds::new(
                        point(text_origin_x + cursor_pos, bounds.top()),
                        size(px(2.0), bounds.bottom() - bounds.top()),
                    ),
                    self.cursor_color,
                )),
            )
        } else {
            (
                Some(fill(
                    Bounds::from_corners(
                        point(
                            text_origin_x + line.x_for_index(selected_range.start),
                            bounds.top(),
                        ),
                        point(
                            text_origin_x + line.x_for_index(selected_range.end),
                            bounds.bottom(),
                        ),
                    ),
                    self.selection_color,
                )),
                None,
            )
        };
        PrepaintState {
            line: Some(line),
            text_origin_x,
            cursor,
            selection,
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
        let (focus_handle, disabled) = {
            let input = self.input.read(cx);
            (input.focus_handle.clone(), input.disabled)
        };
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );
        // Long-press táctil: selecciona la palabra y el arrastre posterior
        // extiende la selección, como en un celular. Solo se reclama si el
        // toque empezó dentro del control (con su padding incluido).
        let hit_bounds = Bounds::new(
            point(
                bounds.left() - self.padding_x,
                bounds.top() - self.padding_y,
            ),
            size(
                bounds.size.width + self.padding_x + self.padding_x,
                bounds.size.height + self.padding_y + self.padding_y,
            ),
        );
        let input = self.input.clone();
        window.on_mouse_event(move |event: &LongPressEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble {
                return;
            }
            match event.phase {
                TouchPhase::Started if !disabled && hit_bounds.contains(&event.start_position) => {
                    input.update(cx, |this, cx| {
                        this.is_selecting = true;
                        window.focus(&this.focus_handle, cx);
                        window.request_virtual_keyboard();
                        let index = this.index_for_mouse_position(event.start_position);
                        this.select_word_at(index, window, cx);
                    });
                    window.capture_long_press(&input);
                    window.prevent_default();
                }
                TouchPhase::Moved if window.has_long_press_capture(&input) => {
                    input.update(cx, |this, cx| {
                        if this.is_selecting {
                            let index = this.index_for_mouse_position(event.position);
                            this.select_to(index, window, cx);
                        }
                    });
                }
                TouchPhase::Ended | TouchPhase::Cancelled
                    if window.has_long_press_capture(&input) =>
                {
                    input.update(cx, |this, _cx| this.is_selecting = false);
                }
                _ => {}
            }
        });
        // Arrastrar fuera del input: los listeners del div solo reciben
        // eventos con hover, así que la selección se sigue con listeners de
        // ventana hasta soltar el botón en cualquier lado. Siempre
        // registrados: si se registraran recién al empezar el drag, el
        // primer movimiento puede llegar antes del próximo paint.
        let input = self.input.clone();
        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
            if phase == DispatchPhase::Bubble {
                input.update(cx, |this, cx| {
                    if this.is_selecting {
                        let index = this.index_for_mouse_position(event.position);
                        this.select_to(index, window, cx);
                    }
                });
            }
        });
        let input = self.input.clone();
        window.on_mouse_event(move |event: &MouseUpEvent, phase, _window, cx| {
            if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                input.update(cx, |this, _cx| this.is_selecting = false);
            }
        });
        let input = self.input.clone();
        window.on_mouse_event(move |_: &MouseExitEvent, phase, _window, cx| {
            if phase == DispatchPhase::Bubble {
                input.update(cx, |this, _cx| this.is_selecting = false);
            }
        });
        let line = prepaint.line.take().unwrap();
        window.with_content_mask(Some(gpui::ContentMask { bounds }), |window| {
            if let Some(selection) = prepaint.selection.take() {
                window.paint_quad(selection)
            }
            line.paint(
                point(prepaint.text_origin_x, bounds.top()),
                window.line_height(),
                gpui::TextAlign::Left,
                None,
                window,
                cx,
            )
            .unwrap();

            if focus_handle.is_focused(window)
                && let Some(cursor) = prepaint.cursor.take()
            {
                window.paint_quad(cursor);
            }
        });

        self.input.update(cx, |input, _cx| {
            input.last_layout = Some(line);
            input.last_bounds = Some(bounds);
        });
    }
}

impl Render for TextInput {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = &self.tokens;
        let focus_handle = self.focus_handle.clone();
        let border_color = if self.bare {
            gpui::hsla(0.0, 0.0, 0.0, 0.0)
        } else if self.error {
            tokens.error
        } else {
            tokens.border
        };
        let horizontal_padding = if self.bare {
            px(0.0)
        } else if self.dense {
            px(8.0)
        } else {
            tokens.control_padding_x
        };
        let vertical_padding = if self.bare {
            px(0.0)
        } else if self.dense {
            px(5.0)
        } else {
            tokens.control_padding_y
        };
        let background = if self.bare {
            gpui::hsla(0.0, 0.0, 0.0, 0.0)
        } else {
            tokens.bg_input
        };
        let disabled = self.disabled;
        let placeholder_color = tokens.text_muted;
        let selection_color = tokens.accent_rgb.with_alpha(0.3);
        let cursor_color = tokens.accent;
        let input_font = if self.mono {
            tokens.mono_font()
        } else if self.bare {
            tokens.font(gpui::FontWeight(600.0))
        } else {
            tokens.font(tokens.font_weight_normal)
        };

        div()
            .id(self.id.clone())
            .flex()
            .items_center()
            .w_full()
            .key_context("CubicTextInput")
            .track_focus(&focus_handle)
            // El hitbox del div incluye padding y borde: clickear dentro no
            // blurea, clickear afuera sí (GPUI no blurea zona no-focuseable).
            .on_mouse_down_out(|_, window, cx| window.blur(cx))
            .cursor(CursorStyle::IBeam)
            .when(disabled, |this| {
                this.opacity(tokens.disabled_opacity).cursor_default()
            })
            .when(!disabled, |this| {
                this.on_action(cx.listener(Self::backspace))
                    .on_action(cx.listener(Self::delete))
                    .on_action(cx.listener(Self::left))
                    .on_action(cx.listener(Self::right))
                    .on_action(cx.listener(Self::select_left))
                    .on_action(cx.listener(Self::select_right))
                    .on_action(cx.listener(Self::select_all))
                    .on_action(cx.listener(Self::home))
                    .on_action(cx.listener(Self::end))
                    .on_action(cx.listener(Self::show_character_palette))
                    .on_action(cx.listener(Self::paste))
                    .on_action(cx.listener(Self::cut))
                    .on_action(cx.listener(Self::copy))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, event: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            this.is_selecting = true;
                            window.focus(&this.focus_handle, cx);
                            window.request_virtual_keyboard();
                            let index = this.index_for_mouse_position(event.position);
                            if event.modifiers.shift {
                                this.select_to(index, window, cx);
                            } else if event.click_count >= 3 {
                                this.select_all_text(window, cx);
                            } else if event.click_count == 2 {
                                // Doble click (o doble tap): palabra completa.
                                this.select_word_at(index, window, cx);
                            } else {
                                this.move_to(index, window, cx);
                            }
                        }),
                    )
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|this, _: &MouseUpEvent, _, _| this.is_selecting = false),
                    )
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(|this, _: &MouseUpEvent, _, _| this.is_selecting = false),
                    )
                    .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                        if this.is_selecting {
                            let index = this.index_for_mouse_position(event.position);
                            this.select_to(index, window, cx);
                        }
                    }))
            })
            .px(horizontal_padding)
            .py(vertical_padding)
            .bg(background)
            .when(!self.bare, |this| {
                this.border_1()
                    .border_color(border_color)
                    .rounded(tokens.radius_sm)
            })
            .text_size(if self.dense {
                px(10.5)
            } else if self.small {
                px(11.2)
            } else if self.bare {
                px(12.6)
            } else {
                tokens.font_size_control
            })
            .text_color(tokens.text_primary)
            .font(input_font.clone())
            .line_height(px(f32::from(if self.dense {
                px(10.5)
            } else if self.small {
                px(11.2)
            } else if self.bare {
                px(12.6)
            } else {
                tokens.font_size_control
            }) * if self.dense { 1.3 } else { tokens.line_height }))
            .child(div().w_full().child(TextElement {
                input: cx.entity(),
                font: input_font,
                align: self.align,
                padding_x: horizontal_padding,
                padding_y: vertical_padding,
                placeholder_color,
                selection_color,
                cursor_color,
            }))
    }
}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

pub struct Checkbox {
    id: SharedString,
    label: Option<SharedString>,
    checked: bool,
    disabled: bool,
    on_toggle: Option<BoxCallback1<bool>>,
}

impl Checkbox {
    pub fn new(id: impl Into<SharedString>, checked: bool) -> Self {
        Self {
            id: id.into(),
            label: None,
            checked,
            disabled: false,
            on_toggle: None,
        }
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_toggle(mut self, handler: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Box::new(handler));
        self
    }

    pub fn render(self, tokens: &Tokens) -> AnyElement {
        let next = !self.checked;
        let on_toggle = self.on_toggle;
        let disabled = self.disabled;
        let checked = self.checked;

        let box_el = div()
            .id(SharedString::from(format!("{}-box", self.id)))
            .flex()
            .items_center()
            .justify_center()
            .size(px(18.0))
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
                this.hover(|style| {
                    style
                        .bg(tokens.accent_hover)
                        .border_color(tokens.accent_hover)
                })
                .child(
                    svg()
                        .path("icons/ui/check.svg")
                        .size(px(12.0))
                        .text_color(tokens.accent_text),
                )
            })
            .when(!checked && !disabled, |this| {
                this.hover(|style| {
                    style
                        .bg(tokens.surface_hover)
                        .border_color(tokens.border_hover)
                })
            });

        let wrapper = div()
            .id(self.id)
            .flex()
            .items_center()
            .gap(tokens.space_md)
            .text_color(tokens.text_secondary)
            .when(disabled, |this| {
                this.opacity(tokens.disabled_opacity).cursor_default()
            })
            .when(!disabled, |this| {
                this.cursor_pointer()
                    .hover(|style| style.text_color(tokens.text_primary))
            })
            .on_mouse_down(MouseButton::Left, move |_event, window, cx| {
                cx.stop_propagation();
                if disabled {
                    return;
                }
                if let Some(handler) = &on_toggle {
                    handler(next, window, cx);
                }
            })
            .child(box_el);

        match self.label {
            Some(label) => wrapper
                .child(div().text_size(tokens.font_size_control).child(label))
                .into_any_element(),
            None => wrapper.into_any_element(),
        }
    }
}

pub struct Switch {
    id: SharedString,
    checked: bool,
    disabled: bool,
    on_toggle: Option<BoxCallback1<bool>>,
}

impl Switch {
    pub fn new(id: impl Into<SharedString>, checked: bool) -> Self {
        Self {
            id: id.into(),
            checked,
            disabled: false,
            on_toggle: None,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_toggle(mut self, handler: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_toggle = Some(Box::new(handler));
        self
    }

    pub fn render(self, tokens: &Tokens) -> AnyElement {
        let next = !self.checked;
        let checked = self.checked;
        let on_toggle = self.on_toggle;
        let disabled = self.disabled;

        let knob = div()
            .absolute()
            .top(px(2.0))
            .left(if checked { px(20.0) } else { px(2.0) })
            .size(px(16.0))
            .rounded_full()
            .bg(if checked {
                tokens.accent_text
            } else {
                tokens.text_muted
            });

        let switch = div()
            .id(self.id)
            .relative()
            .w(px(40.0))
            .h(px(22.0))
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
            .rounded_full()
            .when(checked, |this| {
                this.shadow(vec![tokens.shadow_inset.to_box_shadow()])
            })
            .cursor_pointer()
            .child(knob);

        if disabled {
            switch
                .opacity(tokens.disabled_opacity)
                .cursor_default()
                .into_any_element()
        } else {
            switch
                .when_some(on_toggle, |this, handler| {
                    this.on_click(move |_event, window, cx| handler(next, window, cx))
                })
                .into_any_element()
        }
    }
}

pub struct Slider {
    id: SharedString,
    value: f32,
    min: f32,
    max: f32,
    step: f32,
    tokens: Tokens,
    bounds: Rc<RefCell<Option<Bounds<Pixels>>>>,
    dragging: bool,
    on_change: Option<BoxCallback1<f32>>,
}

impl Slider {
    pub fn new(
        _cx: &mut Context<Self>,
        tokens: Tokens,
        id: impl Into<SharedString>,
        value: f32,
        min: f32,
        max: f32,
        step: f32,
    ) -> Self {
        Self {
            id: id.into(),
            value,
            min,
            max,
            step,
            tokens,
            bounds: Rc::new(RefCell::new(None)),
            dragging: false,
            on_change: None,
        }
    }

    pub fn set_value(&mut self, value: f32, cx: &mut Context<Self>) {
        self.value = value.clamp(self.min, self.max);
        cx.notify();
    }

    pub fn value(&self) -> f32 {
        self.value
    }

    pub fn on_change(mut self, handler: impl Fn(f32, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Box::new(handler));
        self
    }

    fn fraction(&self) -> f32 {
        if (self.max - self.min).abs() < f32::EPSILON {
            0.0
        } else {
            ((self.value - self.min) / (self.max - self.min)).clamp(0.0, 1.0)
        }
    }

    fn update_from_position(&mut self, x: Pixels, window: &mut Window, cx: &mut Context<Self>) {
        let Some(bounds) = *self.bounds.borrow() else {
            return;
        };
        let fraction = ((x - bounds.left()) / bounds.size.width).clamp(0.0, 1.0);
        let raw = self.min + fraction * (self.max - self.min);
        let stepped = if self.step > 0.0 {
            ((raw - self.min) / self.step).round() * self.step + self.min
        } else {
            raw
        };
        self.value = stepped.clamp(self.min, self.max);
        if let Some(handler) = self.on_change.as_ref() {
            handler(self.value, window, cx);
        }
        cx.notify();
    }
}

impl Render for Slider {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = &self.tokens;
        let fraction = self.fraction();
        let bounds_cell = self.bounds.clone();
        let thumb_left = (fraction * 100.0).clamp(0.0, 100.0);

        div()
            .id(self.id.clone())
            .relative()
            .w_full()
            .h(px(20.0))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    this.dragging = true;
                    this.update_from_position(event.position.x, window, cx);
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                if this.dragging {
                    this.update_from_position(event.position.x, window, cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, _| this.dragging = false),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _: &MouseUpEvent, _, _| this.dragging = false),
            )
            .child(
                div()
                    .absolute()
                    .top(px(8.0))
                    .left(px(0.0))
                    .right(px(0.0))
                    .h(px(4.0))
                    .rounded(tokens.radius_sm)
                    .bg(tokens.bg_input),
            )
            .child(
                div()
                    .absolute()
                    .top(px(8.0))
                    .left(px(0.0))
                    .h(px(4.0))
                    .w(relative(fraction))
                    .rounded(tokens.radius_sm)
                    .bg(tokens.accent),
            )
            .child(
                div()
                    .absolute()
                    .top(px(4.0))
                    .left(relative(thumb_left / 100.0))
                    .ml(px(-6.0))
                    .size(px(12.0))
                    .rounded(tokens.radius_sm)
                    .bg(tokens.accent)
                    .border_1()
                    .border_color(tokens.accent)
                    .shadow(vec![tokens.shadow_sm.to_box_shadow()]),
            )
            .child(
                canvas(
                    move |element_bounds, _window, _cx| {
                        *bounds_cell.borrow_mut() = Some(element_bounds);
                    },
                    |_bounds, _state, _window, _cx| {},
                )
                .absolute()
                .size_full(),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::word_range_at;

    #[test]
    fn word_range_at_word_and_edges() {
        assert_eq!(word_range_at("hola mundo", 1), 0..4);
        assert_eq!(word_range_at("hola mundo", 4), 0..4);
        assert_eq!(word_range_at("hola mundo", 5), 5..10);
        assert_eq!(word_range_at("hola mundo", 10), 5..10);
        assert_eq!(word_range_at("hola  mundo", 5), 5..5);
        assert_eq!(word_range_at("", 0), 0..0);
        assert_eq!(word_range_at("a-b_c", 3), 2..5);
        assert_eq!(word_range_at("ñandú x", 2), 0..7);
    }
}
