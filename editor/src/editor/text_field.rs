use std::{
    cell::RefCell,
    ops::Range,
    rc::Rc,
};

use gpui::{
    Bounds, ClipboardItem, ContentMask, Context, CursorStyle, DispatchPhase, ElementInputHandler,
    EntityInputHandler, EventEmitter, FocusHandle, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, ShapedLine, SharedString, Subscription, TextRun,
    UTF16Selection, UnderlineStyle, Window, canvas, div, font, point, prelude::*, px, rgb, size,
};

use crate::theme::{self, rect, tone, ui};

struct LayoutCache {
    bounds: Bounds<Pixels>,
    line: Option<ShapedLine>,
    scroll_x: f32,
}

impl Default for LayoutCache {
    fn default() -> Self {
        Self {
            bounds: Bounds::default(),
            line: None,
            scroll_x: 0.0,
        }
    }
}

#[derive(Clone)]
enum SelectMode {
    Char,
    Word { anchor: Range<usize> },
}

#[derive(Clone, Copy)]
pub(super) enum NumberKind {
    Decimal,
    Integer,
    Angle,
}

#[derive(Clone, Copy)]
pub(super) struct NumberScrub {
    pub kind: NumberKind,
    pub step: f64,
    pub pixels_per_step: f32,
}

struct NumberPress {
    origin: Point<Pixels>,
    original: String,
    initial: f64,
    moved: bool,
    edit_on_click: bool,
}

impl NumberPress {
    fn value_at(
        &mut self,
        position: Point<Pixels>,
        shift: bool,
        scrub: NumberScrub,
    ) -> Option<String> {
        let offset = position - self.origin;
        let dx = f32::from(offset.x);
        if !self.moved && dx.hypot(f32::from(offset.y)) < 4.0 {
            return None;
        }
        self.moved = true;
        let steps = f64::from(dx / scrub.pixels_per_step).round();
        if steps == 0.0 {
            return Some(self.original.clone());
        }
        let step = if shift && !matches!(scrub.kind, NumberKind::Integer) {
            scrub.step * 0.1
        } else {
            scrub.step
        };
        let value = self.initial + steps * step;
        let value = if matches!(scrub.kind, NumberKind::Angle) {
            (value * 1000.0).round().rem_euclid(360000.0) / 1000.0
        } else {
            value
        };
        if !value.is_finite() {
            return Some(self.original.clone());
        }
        let text = format!("{value:.3}");
        Some(text.trim_end_matches('0').trim_end_matches('.').to_owned())
    }
}

enum NumberState {
    Browse,
    Pressed(NumberPress),
    Editing(String),
}

struct NumberInput {
    scrub: NumberScrub,
    state: NumberState,
    enabled: bool,
    _focus: Subscription,
    _blur: Subscription,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TextFieldEvent {
    Submit,
    Cancel,
}

pub(super) struct TextField {
    focus: FocusHandle,
    placeholder: SharedString,
    value: String,
    selection: Range<usize>,
    selection_reversed: bool,
    marked_range: Option<Range<usize>>,
    select_mode: Option<SelectMode>,
    layout: Rc<RefCell<LayoutCache>>,
    compact: bool,
    mono: bool,
    emit_events: bool,
    number: Option<NumberInput>,
}

impl EventEmitter<TextFieldEvent> for TextField {}

impl TextField {
    pub fn new(
        initial: impl Into<String>,
        placeholder: impl Into<SharedString>,
        cx: &mut Context<Self>,
    ) -> Self {
        let value = initial.into();
        let len = value.len();
        Self {
            focus: cx.focus_handle().tab_stop(true),
            placeholder: placeholder.into(),
            value,
            selection: len..len,
            selection_reversed: false,
            marked_range: None,
            select_mode: None,
            layout: Rc::new(RefCell::new(LayoutCache::default())),
            compact: false,
            mono: false,
            emit_events: false,
            number: None,
        }
    }

    pub fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }

    pub fn mono(mut self, mono: bool) -> Self {
        self.mono = mono;
        self
    }

    pub fn emit_events(mut self, emit: bool) -> Self {
        self.emit_events = emit;
        self
    }

    pub fn number_input(
        mut self,
        scrub: NumberScrub,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        self.number = Some(NumberInput {
            scrub,
            state: NumberState::Browse,
            enabled: true,
            _focus: cx.on_focus(&self.focus, window, |field, _, _| field.begin_number_edit()),
            _blur: cx.on_blur(&self.focus, window, |field, _, cx| {
                field.end_number_edit(false, cx)
            }),
        });
        self
    }

    pub fn set_number_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if let Some(number) = &mut self.number {
            number.enabled = enabled;
            if !enabled && matches!(number.state, NumberState::Pressed(_)) {
                if let NumberState::Pressed(press) =
                    std::mem::replace(&mut number.state, NumberState::Browse)
                {
                    self.replace_value(press.original, cx);
                }
            }
        }
    }

    pub fn reset_number_input(&mut self) {
        if let Some(number) = &mut self.number {
            number.state = NumberState::Browse;
        }
        self.select_mode = None;
        self.marked_range = None;
    }

    pub fn set_text(&mut self, value: impl Into<String>, cx: &mut Context<Self>) {
        let next = value.into();
        if let Some(number) = &mut self.number {
            match &mut number.state {
                NumberState::Editing(original) => {
                    if *original == next {
                        return;
                    }
                    *original = next.clone();
                }
                NumberState::Pressed(press) if press.original == next => return,
                NumberState::Pressed(_) => number.state = NumberState::Browse,
                NumberState::Browse => {}
            }
        }
        self.replace_value(next, cx);
    }

    fn replace_value(&mut self, next: String, cx: &mut Context<Self>) {
        if self.value == next {
            return;
        }
        let len = next.len();
        self.value = next;
        self.selection = len..len;
        self.selection_reversed = false;
        self.marked_range = None;
        self.select_mode = None;
        self.layout.borrow_mut().scroll_x = 0.0;
        cx.notify();
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    pub fn text(&self) -> &str {
        &self.value
    }

    pub fn is_composing(&self) -> bool {
        self.marked_range.is_some()
    }

    fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selection.start
        } else {
            self.selection.end
        }
    }

    fn move_to(&mut self, offset: usize, keep_anchor: bool) {
        let offset = clamp_char_boundary(&self.value, offset);
        if keep_anchor {
            let anchor = if self.selection_reversed {
                self.selection.end
            } else {
                self.selection.start
            };
            if offset < anchor {
                self.selection = offset..anchor;
                self.selection_reversed = true;
            } else {
                self.selection = anchor..offset;
                self.selection_reversed = false;
            }
        } else {
            self.selection = offset..offset;
            self.selection_reversed = false;
        }
        self.marked_range = None;
    }

    fn delete_selection_or(&mut self, forward: bool, word: bool) {
        self.select_mode = None;
        if self.selection.start != self.selection.end {
            let range = self.selection.clone();
            self.value.replace_range(range.clone(), "");
            self.selection = range.start..range.start;
            self.selection_reversed = false;
            self.marked_range = None;
            return;
        }
        let cursor = self.selection.start;
        let target = if forward {
            if word {
                next_word_boundary(&self.value, cursor)
            } else {
                next_char_boundary(&self.value, cursor).unwrap_or(cursor)
            }
        } else if word {
            prev_word_boundary(&self.value, cursor)
        } else {
            prev_char_boundary(&self.value, cursor).unwrap_or(cursor)
        };
        if target != cursor {
            let range = cursor.min(target)..cursor.max(target);
            self.value.replace_range(range.clone(), "");
            self.selection = range.start..range.start;
        }
        self.selection_reversed = false;
        self.marked_range = None;
    }

    fn replace_utf8(&mut self, range: Range<usize>, text: &str) {
        let start = clamp_char_boundary(&self.value, range.start);
        let end = clamp_char_boundary(&self.value, range.end.max(start));
        let clean = text.replace(['\r', '\n'], " ");
        self.value.replace_range(start..end, &clean);
        let next = start + clean.len();
        self.selection = next..next;
        self.selection_reversed = false;
        self.marked_range = None;
        self.select_mode = None;
    }

    fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.number.as_ref().is_some_and(|number| !number.enabled) {
            return;
        }
        self.begin_number_edit();
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        let ctrl = modifiers.control && !modifiers.platform && !modifiers.alt;

        if ctrl {
            if key.eq_ignore_ascii_case("a") {
                self.selection = 0..self.value.len();
                self.selection_reversed = false;
                self.marked_range = None;
                self.select_mode = None;
            } else if key.eq_ignore_ascii_case("c") {
                if self.selection.start != self.selection.end {
                    cx.write_to_clipboard(ClipboardItem::new_string(
                        self.value[self.selection.clone()].to_owned(),
                    ));
                }
            } else if key.eq_ignore_ascii_case("x") {
                if self.selection.start != self.selection.end {
                    let copied = self.value[self.selection.clone()].to_owned();
                    cx.write_to_clipboard(ClipboardItem::new_string(copied));
                    self.delete_selection_or(false, false);
                }
            } else if key.eq_ignore_ascii_case("v") {
                if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                    let range = self.marked_range.clone().unwrap_or(self.selection.clone());
                    self.replace_utf8(range, &text);
                }
            } else {
                match key {
                    "backspace" => self.delete_selection_or(false, true),
                    "delete" => self.delete_selection_or(true, true),
                    "left" => {
                        let target = prev_word_boundary(&self.value, self.cursor_offset());
                        self.move_to(target, modifiers.shift);
                        self.select_mode = None;
                    }
                    "right" => {
                        let target = next_word_boundary(&self.value, self.cursor_offset());
                        self.move_to(target, modifiers.shift);
                        self.select_mode = None;
                    }
                    "home" => {
                        self.move_to(0, modifiers.shift);
                        self.select_mode = None;
                    }
                    "end" => {
                        self.move_to(self.value.len(), modifiers.shift);
                        self.select_mode = None;
                    }
                    _ => return,
                }
            }
            window.prevent_default();
            cx.stop_propagation();
            cx.notify();
            return;
        }

        if modifiers.alt {
            return;
        }

        match key {
            "backspace" => {
                self.delete_selection_or(false, false);
            }
            "delete" => {
                self.delete_selection_or(true, false);
            }
            "left" => {
                if !modifiers.shift && self.selection.start != self.selection.end {
                    self.move_to(self.selection.start, false);
                } else {
                    let target = prev_char_boundary(&self.value, self.cursor_offset())
                        .unwrap_or(self.cursor_offset());
                    self.move_to(target, modifiers.shift);
                }
                self.select_mode = None;
            }
            "right" => {
                if !modifiers.shift && self.selection.start != self.selection.end {
                    self.move_to(self.selection.end, false);
                } else {
                    let target = next_char_boundary(&self.value, self.cursor_offset())
                        .unwrap_or(self.cursor_offset());
                    self.move_to(target, modifiers.shift);
                }
                self.select_mode = None;
            }
            "home" => {
                self.move_to(0, modifiers.shift);
                self.select_mode = None;
            }
            "end" => {
                self.move_to(self.value.len(), modifiers.shift);
                self.select_mode = None;
            }
            "tab" => {
                self.select_mode = None;
                if modifiers.shift {
                    window.focus_prev();
                } else {
                    window.focus_next();
                }
            }
            // Esc / Enter 仅在非 IME 组合态时冒泡给外层弹窗，或触发提交/取消事件。
            "escape" | "enter" => {
                if self.marked_range.is_some() && (self.number.is_none() || key == "enter") {
                    window.prevent_default();
                    cx.stop_propagation();
                    return;
                }
                if self.number.is_some() {
                    self.end_number_edit(key == "escape", cx);
                    window.blur();
                    window.prevent_default();
                    cx.stop_propagation();
                } else if self.emit_events {
                    cx.emit(if key == "enter" {
                        TextFieldEvent::Submit
                    } else {
                        TextFieldEvent::Cancel
                    });
                    window.prevent_default();
                    cx.stop_propagation();
                }
                return;
            }
            _ => {
                // 常规字符输入交由 GPUI EntityInputHandler（支持 IME）。
                return;
            }
        }
        window.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }

    fn begin_number_edit(&mut self) {
        if let Some(number) = &mut self.number
            && number.enabled
            && matches!(number.state, NumberState::Browse)
        {
            number.state = NumberState::Editing(self.value.clone());
        }
    }

    fn end_number_edit(&mut self, cancel: bool, cx: &mut Context<Self>) {
        let Some(number) = &mut self.number else {
            return;
        };
        let NumberState::Editing(original) = &number.state else {
            return;
        };
        let changed = *original != self.value;
        let restored = cancel.then(|| original.clone());
        number.state = NumberState::Browse;
        self.select_mode = None;
        self.marked_range = None;
        if let Some(original) = restored {
            self.replace_value(original, cx);
        } else if changed {
            cx.emit(TextFieldEvent::Submit);
        }
        cx.notify();
    }

    pub fn begin_number_press(
        &mut self,
        origin: Point<Pixels>,
        edit_on_click: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(number) = &mut self.number else {
            return;
        };
        if !number.enabled || !matches!(number.state, NumberState::Browse) {
            return;
        }
        let initial = self
            .value
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
            .unwrap_or(0.0);
        let initial = if matches!(number.scrub.kind, NumberKind::Angle) && initial == 999.0 {
            0.0
        } else {
            initial
        };
        self.select_mode = None;
        number.state = NumberState::Pressed(NumberPress {
            origin,
            original: self.value.clone(),
            initial,
            moved: false,
            edit_on_click,
        });
        cx.notify();
    }

    fn capture_number_press(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(number) = &self.number else { return };
        let editing = matches!(number.state, NumberState::Editing(_));
        if event.button != MouseButton::Left {
            if !editing {
                window.prevent_default();
            }
            return;
        }
        if number.enabled && editing && self.focus.is_focused(window) {
            return;
        }
        if editing && !self.focus.is_focused(window) {
            self.end_number_edit(false, cx);
        }
        self.begin_number_press(event.position, true, cx);
        window.prevent_default();
        cx.stop_propagation();
    }

    fn move_number_press(
        &mut self,
        position: Point<Pixels>,
        shift: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(number) = &mut self.number else {
            return;
        };
        let NumberState::Pressed(press) = &mut number.state else {
            return;
        };
        let was_dragging = press.moved;
        if let Some(value) = press.value_at(position, shift, number.scrub) {
            if !was_dragging {
                window.blur();
            }
            self.replace_value(value, cx);
        }
    }

    fn finish_number_press(
        &mut self,
        position: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(number) = &mut self.number else {
            return;
        };
        let NumberState::Pressed(press) = std::mem::replace(&mut number.state, NumberState::Browse)
        else {
            return;
        };
        if press.moved {
            if self.value != press.original {
                cx.emit(TextFieldEvent::Submit);
            }
        } else if let Some(position) = position.filter(|_| press.edit_on_click && number.enabled) {
            self.begin_number_edit();
            window.focus(&self.focus);
            self.move_to(self.index_for_mouse_position(position), false);
        }
        cx.notify();
    }

    fn number_pressed(&self) -> bool {
        self.number
            .as_ref()
            .is_some_and(|number| matches!(number.state, NumberState::Pressed(_)))
    }

    fn handle_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus);
        let offset = self.index_for_mouse_position(event.position);
        if event.click_count >= 3 {
            self.selection = 0..self.value.len();
            self.selection_reversed = false;
            self.marked_range = None;
            self.select_mode = None;
        } else if event.click_count == 2 {
            let range = word_range_at(&self.value, offset);
            self.selection = range.clone();
            self.selection_reversed = false;
            self.marked_range = None;
            self.select_mode = Some(SelectMode::Word { anchor: range });
        } else {
            self.move_to(offset, event.modifiers.shift);
            self.select_mode = Some(SelectMode::Char);
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn handle_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.number_pressed() {
            if event.pressed_button == Some(MouseButton::Left) {
                self.move_number_press(event.position, event.modifiers.shift, window, cx);
            } else {
                self.finish_number_press(None, window, cx);
            }
            return;
        }
        let Some(mode) = self.select_mode.clone() else {
            return;
        };
        if !event.dragging() {
            self.select_mode = None;
            return;
        }
        let offset = self.index_for_mouse_position(event.position);
        match mode {
            SelectMode::Char => {
                self.move_to(offset, true);
            }
            SelectMode::Word { anchor } => {
                let current = word_range_at(&self.value, offset);
                if current.start < anchor.start {
                    self.selection = current.start..anchor.end;
                    self.selection_reversed = true;
                } else {
                    self.selection = anchor.start..current.end.max(anchor.end);
                    self.selection_reversed = false;
                }
                self.marked_range = None;
            }
        }
        cx.notify();
    }

    fn handle_mouse_up(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.number_pressed() {
            self.move_number_press(event.position, event.modifiers.shift, window, cx);
            self.finish_number_press(Some(event.position), window, cx);
        }
        self.select_mode = None;
    }

    fn index_for_mouse_position(&self, position: Point<Pixels>) -> usize {
        let cache = self.layout.borrow();
        let Some(line) = &cache.line else {
            return self.value.len();
        };
        let local_x = f32::from(position.x - cache.bounds.origin.x) + cache.scroll_x;
        clamp_char_boundary(&self.value, line.closest_index_for_x(px(local_x.max(0.0))))
    }

    fn offset_to_utf16(&self, offset: usize) -> usize {
        let offset = clamp_char_boundary(&self.value, offset);
        self.value[..offset].encode_utf16().count()
    }

    fn offset_from_utf16(&self, utf16_offset: usize) -> usize {
        let mut units = 0usize;
        for (byte_index, ch) in self.value.char_indices() {
            if units >= utf16_offset {
                return byte_index;
            }
            units += ch.len_utf16();
        }
        self.value.len()
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }

    fn range_from_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(range.start)..self.offset_from_utf16(range.end)
    }
}

impl EntityInputHandler for TextField {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range_utf16);
        adjusted_range.replace(self.range_to_utf16(&range));
        Some(self.value[range].to_owned())
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.range_to_utf16(&self.selection),
            reversed: self.selection_reversed,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked_range
            .as_ref()
            .map(|range| self.range_to_utf16(range))
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.marked_range = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|r| self.range_from_utf16(r))
            .or_else(|| self.marked_range.clone())
            .unwrap_or_else(|| self.selection.clone());
        self.replace_utf8(range, text);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|r| self.range_from_utf16(r))
            .or_else(|| self.marked_range.clone())
            .unwrap_or_else(|| self.selection.clone());
        let start = clamp_char_boundary(&self.value, range.start);
        let end = clamp_char_boundary(&self.value, range.end.max(start));
        let clean = new_text.replace(['\r', '\n'], " ");
        self.value.replace_range(start..end, &clean);
        if clean.is_empty() {
            self.marked_range = None;
            self.selection = start..start;
        } else {
            let marked_end = start + clean.len();
            self.marked_range = Some(start..marked_end);
            if let Some(rel) = new_selected_range_utf16 {
                let base_utf16 = self.offset_to_utf16(start);
                self.selection =
                    self.range_from_utf16(&((base_utf16 + rel.start)..(base_utf16 + rel.end)));
            } else {
                self.selection = marked_end..marked_end;
            }
        }
        self.selection_reversed = false;
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        element_bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let cache = self.layout.borrow();
        let range = self.range_from_utf16(&range_utf16);
        let (start_x, end_x) = if let Some(line) = &cache.line {
            let s = f32::from(line.x_for_index(range.start)) - cache.scroll_x;
            let e = f32::from(line.x_for_index(range.end)) - cache.scroll_x;
            (s.max(0.0), e.max(s + 1.0))
        } else {
            (0.0, 2.0)
        };
        Some(Bounds::new(
            point(
                cache.bounds.origin.x + px(start_x),
                element_bounds.origin.y,
            ),
            size(px((end_x - start_x).max(2.0)), element_bounds.size.height),
        ))
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        let offset = self.index_for_mouse_position(point);
        Some(self.offset_to_utf16(offset))
    }
}

impl Render for TextField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus.is_focused(window);
        let focus = self.focus.clone();
        let entity = cx.entity().clone();
        let layout = self.layout.clone();
        let value = self.value.clone();
        let placeholder = self.placeholder.clone();
        let selection = self.selection.clone();
        let cursor = self.cursor_offset();
        let marked = self.marked_range.clone();

        let compact = self.compact;
        let mono = self.mono;
        let accepts_text = self.number.as_ref().is_none_or(|number| number.enabled);
        let field_height = ui(if compact { 22.0 } else { 30.0 });
        let field_px = ui(if compact { 6.0 } else { 9.0 });
        let field_radius = if compact { ui(4.0) } else { px(theme::RADIUS) };

        div()
            .id("text-field")
            .track_focus(&self.focus)
            .h(field_height)
            .w_full()
            .px(field_px)
            .flex()
            .items_center()
            .rounded(field_radius)
            .border_1()
            .border_color(rgb(if focused {
                theme::BLUE_TRACK
            } else {
                theme::DIVIDER
            }))
            .bg(rgb(theme::CANVAS))
            .when(accepts_text, |field| {
                field.cursor(if self.number.is_some() && !focused {
                    CursorStyle::ResizeLeftRight
                } else {
                    CursorStyle::IBeam
                })
            })
            .overflow_hidden()
            .when(self.number.is_some(), |field| {
                field.capture_any_mouse_down(cx.listener(Self::capture_number_press))
            })
            .on_mouse_down(MouseButton::Left, cx.listener(Self::handle_mouse_down))
            .on_key_down(cx.listener(Self::handle_key_down))
            .child(
                canvas(
                    |bounds, _, _| bounds,
                    move |bounds, _, window, cx| {
                        if accepts_text {
                            window.handle_input(
                                &focus,
                                ElementInputHandler::new(bounds, entity.clone()),
                                cx,
                            );
                        }

                        // 窗口级追踪拖拽选中，光标拖出输入框或弹窗边界时依然保持流畅选区。
                        let move_entity = entity.clone();
                        window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                            if phase == DispatchPhase::Bubble
                                && (move_entity.read(cx).select_mode.is_some()
                                    || move_entity.read(cx).number_pressed())
                            {
                                move_entity
                                    .update(cx, |field, cx| field.handle_mouse_move(event, window, cx));
                            }
                        });
                        let up_entity = entity.clone();
                        window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                            if phase == DispatchPhase::Bubble
                                && event.button == MouseButton::Left
                                && (up_entity.read(cx).select_mode.is_some()
                                    || up_entity.read(cx).number_pressed())
                            {
                                up_entity
                                    .update(cx, |field, cx| field.handle_mouse_up(event, window, cx));
                            }
                        });

                        let font_size = ui(if compact { 11.5 } else { 12.5 });
                        let font_name = if mono { theme::MONO } else { theme::FONT };
                        let text_color = if mono { theme::BLUE_TEXT } else { theme::BRIGHT };
                        let line_height = bounds.size.height;
                        let is_empty = value.is_empty();
                        let display: SharedString = if is_empty {
                            placeholder.clone()
                        } else {
                            value.clone().into()
                        };

                        let runs = if is_empty {
                            vec![TextRun {
                                len: display.len(),
                                font: font(font_name),
                                color: tone(theme::MUTED, 0.72),
                                background_color: None,
                                underline: None,
                                strikethrough: None,
                            }]
                        } else if let Some(marked) = &marked
                            && marked.start < marked.end
                            && marked.end <= value.len()
                        {
                            let mut runs = Vec::new();
                            if marked.start > 0 {
                                runs.push(TextRun {
                                    len: marked.start,
                                    font: font(font_name),
                                    color: rgb(text_color).into(),
                                    background_color: None,
                                    underline: None,
                                    strikethrough: None,
                                });
                            }
                            runs.push(TextRun {
                                len: marked.end - marked.start,
                                font: font(font_name),
                                color: rgb(text_color).into(),
                                background_color: None,
                                underline: Some(UnderlineStyle {
                                    thickness: px(1.0),
                                    color: Some(rgb(theme::BLUE_TEXT).into()),
                                    wavy: false,
                                }),
                                strikethrough: None,
                            });
                            if marked.end < value.len() {
                                runs.push(TextRun {
                                    len: value.len() - marked.end,
                                    font: font(font_name),
                                    color: rgb(text_color).into(),
                                    background_color: None,
                                    underline: None,
                                    strikethrough: None,
                                });
                            }
                            runs
                        } else {
                            vec![TextRun {
                                len: display.len(),
                                font: font(font_name),
                                color: rgb(text_color).into(),
                                background_color: None,
                                underline: None,
                                strikethrough: None,
                            }]
                        };

                        let shaped = window
                            .text_system()
                            .shape_line(display, font_size, &runs, None);

                        let view_width = f32::from(bounds.size.width).max(1.0);
                        let cursor_x = if is_empty {
                            0.0
                        } else {
                            f32::from(shaped.x_for_index(cursor))
                        };
                        let mut cache = layout.borrow_mut();
                        if cursor_x - cache.scroll_x > view_width - 4.0 {
                            cache.scroll_x = (cursor_x - view_width + 12.0).max(0.0);
                        } else if cursor_x < cache.scroll_x {
                            cache.scroll_x = (cursor_x - 8.0).max(0.0);
                        }
                        if f32::from(shaped.width) <= view_width {
                            cache.scroll_x = 0.0;
                        }
                        let scroll_x = cache.scroll_x;
                        cache.bounds = bounds;
                        cache.line = if is_empty { None } else { Some(shaped.clone()) };
                        drop(cache);

                        window.with_content_mask(Some(ContentMask { bounds }), |window| {
                            if focused && !is_empty && selection.start != selection.end {
                                let start_x =
                                    f32::from(shaped.x_for_index(selection.start)) - scroll_x;
                                let end_x = f32::from(shaped.x_for_index(selection.end)) - scroll_x;
                                let left = start_x.clamp(0.0, view_width);
                                let right = end_x.clamp(0.0, view_width);
                                if right > left {
                                    let sel_bounds = Bounds::new(
                                        point(
                                            bounds.origin.x + px(left),
                                            bounds.origin.y + ui(4.0),
                                        ),
                                        size(px(right - left), bounds.size.height - ui(8.0)),
                                    );
                                    rect(window, sel_bounds, 2.0, tone(theme::BLUE, 0.42));
                                }
                            }

                            let text_origin = point(bounds.origin.x - px(scroll_x), bounds.origin.y);
                            let _ = shaped.paint(text_origin, line_height, window, cx);

                            if focused && selection.start == selection.end {
                                let caret_x = (cursor_x - scroll_x).clamp(0.0, view_width - 1.5);
                                let caret_bounds = Bounds::new(
                                    point(
                                        bounds.origin.x + px(caret_x),
                                        bounds.origin.y + ui(5.0),
                                    ),
                                    size(px(1.5), bounds.size.height - ui(10.0)),
                                );
                                rect(window, caret_bounds, 0.5, rgb(theme::BRIGHT).into());
                            }
                        });
                    },
                )
                .size_full(),
            )
    }
}

fn clamp_char_boundary(text: &str, offset: usize) -> usize {
    let mut index = offset.min(text.len());
    while index > 0 && !text.is_char_boundary(index) {
        index -= 1;
    }
    index
}

fn prev_char_boundary(text: &str, offset: usize) -> Option<usize> {
    let offset = clamp_char_boundary(text, offset);
    if offset == 0 {
        return None;
    }
    text[..offset].char_indices().next_back().map(|(i, _)| i)
}

fn next_char_boundary(text: &str, offset: usize) -> Option<usize> {
    let offset = clamp_char_boundary(text, offset);
    if offset >= text.len() {
        return None;
    }
    text[offset..]
        .chars()
        .next()
        .map(|ch| offset + ch.len_utf8())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CharClass {
    Whitespace,
    Word,
    Punct,
}

fn char_class(ch: char) -> CharClass {
    if ch.is_whitespace() {
        CharClass::Whitespace
    } else if ch.is_alphanumeric() || ch == '_' {
        CharClass::Word
    } else {
        CharClass::Punct
    }
}

fn prev_word_boundary(text: &str, offset: usize) -> usize {
    let mut index = clamp_char_boundary(text, offset);
    while let Some(prev) = prev_char_boundary(text, index) {
        if let Some(ch) = text[prev..index].chars().next()
            && char_class(ch) == CharClass::Whitespace
        {
            index = prev;
        } else {
            break;
        }
    }
    let Some(prev) = prev_char_boundary(text, index) else {
        return index;
    };
    let Some(ch) = text[prev..index].chars().next() else {
        return index;
    };
    let target_class = char_class(ch);
    index = prev;
    while let Some(prev) = prev_char_boundary(text, index) {
        if let Some(ch) = text[prev..index].chars().next()
            && char_class(ch) == target_class
        {
            index = prev;
        } else {
            break;
        }
    }
    index
}

fn next_word_boundary(text: &str, offset: usize) -> usize {
    let mut index = clamp_char_boundary(text, offset);
    while let Some(next) = next_char_boundary(text, index) {
        if let Some(ch) = text[index..next].chars().next()
            && char_class(ch) == CharClass::Whitespace
        {
            index = next;
        } else {
            break;
        }
    }
    let Some(next) = next_char_boundary(text, index) else {
        return index;
    };
    let Some(ch) = text[index..next].chars().next() else {
        return index;
    };
    let target_class = char_class(ch);
    index = next;
    while let Some(next) = next_char_boundary(text, index) {
        if let Some(ch) = text[index..next].chars().next()
            && char_class(ch) == target_class
        {
            index = next;
        } else {
            break;
        }
    }
    index
}

fn word_range_at(text: &str, offset: usize) -> Range<usize> {
    if text.is_empty() {
        return 0..0;
    }
    let mut index = clamp_char_boundary(text, offset);
    if index == text.len() {
        index = prev_char_boundary(text, index).unwrap_or(0);
    }
    let Some(ch) = text[index..].chars().next() else {
        return index..index;
    };
    let target_class = char_class(ch);
    let mut start = index;
    while let Some(prev) = prev_char_boundary(text, start) {
        if let Some(c) = text[prev..start].chars().next()
            && char_class(c) == target_class
        {
            start = prev;
        } else {
            break;
        }
    }
    let mut end = index + ch.len_utf8();
    while let Some(next) = next_char_boundary(text, end) {
        if let Some(c) = text[end..next].chars().next()
            && char_class(c) == target_class
        {
            end = next;
        } else {
            break;
        }
    }
    start..end
}

#[cfg(test)]
mod tests {
    use super::{NumberKind, NumberPress, NumberScrub, point, px};

    #[test]
    fn number_drag_ignores_a_click_with_jitter_and_stays_a_drag_after_crossing_threshold() {
        let origin = point(px(10.0), px(10.0));
        let mut press = NumberPress {
            origin,
            original: "1.25".into(),
            initial: 1.25,
            moved: false,
            edit_on_click: true,
        };
        let scrub = NumberScrub {
            kind: NumberKind::Decimal,
            step: 0.1,
            pixels_per_step: 4.0,
        };
        assert_eq!(
            press.value_at(point(px(12.0), px(12.0)), false, scrub),
            None
        );
        assert!(!press.moved);
        assert_eq!(
            press
                .value_at(point(px(14.0), px(10.0)), false, scrub)
                .as_deref(),
            Some("1.35")
        );
        assert_eq!(
            press.value_at(origin, false, scrub).as_deref(),
            Some("1.25")
        );
        assert!(press.moved);
    }

    #[test]
    fn number_drag_wraps_angles_and_uses_fine_steps_for_decimal_values() {
        let origin = point(px(0.0), px(0.0));
        let mut press = NumberPress {
            origin,
            original: "359".into(),
            initial: 359.0,
            moved: false,
            edit_on_click: true,
        };
        let right = point(px(8.0), px(0.0));
        let angle = NumberScrub {
            kind: NumberKind::Angle,
            step: 1.0,
            pixels_per_step: 4.0,
        };
        assert_eq!(press.value_at(right, false, angle).as_deref(), Some("1"));
        assert_eq!(press.value_at(right, true, angle).as_deref(), Some("359.2"));
        let integer = NumberScrub {
            kind: NumberKind::Integer,
            step: 1.0,
            pixels_per_step: 6.0,
        };
        assert_eq!(press.value_at(right, true, integer).as_deref(), Some("360"));
    }
}
