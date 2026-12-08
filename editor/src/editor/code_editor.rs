use std::{
    cell::RefCell,
    ops::Range,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{
    Bounds, ClipboardItem, Context, CursorStyle, ElementInputHandler, EntityInputHandler,
    EventEmitter, FocusHandle, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, ScrollWheelEvent, ShapedLine, SharedString, TextRun,
    UTF16Selection, UnderlineStyle, Window, canvas, div, font, point, prelude::*, px, rgb, size,
};

use crate::theme::{self, rect, scaled, tone, ui};

pub(crate) const DEFAULT_BACKGROUND_TEMPLATE: &str = "\
// 背景着色器写法与 src/rp/shaders/glsl/adrb_bg_*.h 相同。
// uv 为屏幕坐标，world 为棋盘世界坐标，songTime 为原曲秒数。
vec3 drawBackground_custom(vec2 uv, highp vec2 world, highp float songTime) {
    vec2 centered = uv - 0.5;
    float radial = length(centered * vec2(1.5, 1.0));
    float pulse = 0.5 + 0.5 * sin(songTime * 3.14159265);
    vec3 base = mix(
        vec3(0.05, 0.06, 0.10),
        vec3(0.11, 0.15, 0.25),
        1.0 - smoothstep(0.0, 0.88, radial)
    );
    float grid = smoothstep(
        0.96,
        1.0,
        max(abs(sin(world.x * 1.5707963)), abs(sin(world.y * 1.5707963)))
    );
    return base + vec3(0.16, 0.28, 0.48) * grid * (0.24 + 0.18 * pulse);
}
";

pub(super) const SHADER_PLACEHOLDER: &[&str] = &[
    "// 在此编写或粘贴背景着色器代码（与 adrb_bg_artificial_chariot.h 写法一致）",
    "// 可使用 uv、world、songTime、graphicsSample、decodeBoardView、boardPoint、EXTRA_ACTOR_UNIFORM1..4 等",
    "vec3 drawBackground_custom(vec2 uv, highp vec2 world, highp float songTime) {",
    "    return vec3(0.05, 0.06, 0.09);",
    "}",
];

pub(super) const JSON_PLACEHOLDER: &[&str] = &[
    "{",
    "  \"angle_data\": [0.0],",
    "  \"settings\": { \"bpm\": 120.0 },",
    "  \"actions\": []",
    "}",
];

const MAX_UNDO: usize = 200;
const MERGE_WINDOW: Duration = Duration::from_millis(600);
const SCROLLBAR_WIDTH: f32 = scaled(8.0);

const SYN_COMMENT: u32 = 0x6a9955;
const SYN_PREPROC: u32 = 0xc586c0;
const SYN_KEYWORD: u32 = 0x7aa2f7;
const SYN_TYPE: u32 = 0x4ec9b0;
const SYN_BUILTIN: u32 = 0xdcdcaa;
const SYN_NUMBER: u32 = 0xb5cea8;
const SYN_PUNCT: u32 = 0x9ea7b3;
const SYN_JSON_KEY: u32 = 0x9cdcfe;
const SYN_JSON_STRING: u32 = 0xce9178;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum CodeSyntax {
    Glsl,
    Json,
}

impl CodeSyntax {
    fn indent(self) -> &'static str {
        match self {
            Self::Glsl => "    ",
            Self::Json => "  ",
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum CodeEditorEvent {
    Changed,
    ApplyNow,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EditKind {
    Insert,
    Delete,
    Other,
}

#[derive(Clone)]
struct Snapshot {
    value: String,
    selection: Range<usize>,
    selection_reversed: bool,
}

struct LayoutCache {
    bounds: Bounds<Pixels>,
    gutter_width: f32,
    content_left: f32,
    content_top: f32,
    line_height: f32,
    char_width: f32,
    scroll_x: f32,
    scroll_y: f32,
    max_scroll_y: f32,
    max_scroll_x: f32,
    visible_lines: Vec<(usize, ShapedLine)>,
    scrollbar_thumb: Option<Bounds<Pixels>>,
    scrollbar_track: Option<Bounds<Pixels>>,
}

impl Default for LayoutCache {
    fn default() -> Self {
        Self {
            bounds: Bounds::default(),
            gutter_width: scaled(44.0),
            content_left: scaled(52.0),
            content_top: scaled(8.0),
            line_height: scaled(19.0),
            char_width: scaled(7.5),
            scroll_x: 0.0,
            scroll_y: 0.0,
            max_scroll_y: 0.0,
            max_scroll_x: 0.0,
            visible_lines: Vec::new(),
            scrollbar_thumb: None,
            scrollbar_track: None,
        }
    }
}

#[derive(Clone, Copy)]
enum DragMode {
    Select,
    Scrollbar {
        origin_y: f32,
        initial_scroll_y: f32,
    },
}

pub(super) struct CodeEditor {
    id: &'static str,
    syntax: CodeSyntax,
    placeholder: &'static [&'static str],
    focus: FocusHandle,
    value: String,
    line_starts: Vec<usize>,
    block_comment_at_line: Vec<bool>,
    selection: Range<usize>,
    selection_reversed: bool,
    marked_range: Option<Range<usize>>,
    preferred_x: Option<f32>,
    error_line: Option<usize>,
    ensure_cursor_visible: bool,
    drag: Option<DragMode>,
    undo_stack: Vec<Snapshot>,
    redo_stack: Vec<Snapshot>,
    last_edit: Option<(EditKind, Instant)>,
    layout: Rc<RefCell<LayoutCache>>,
}

impl EventEmitter<CodeEditorEvent> for CodeEditor {}

impl CodeEditor {
    pub fn new(
        id: &'static str,
        syntax: CodeSyntax,
        placeholder: &'static [&'static str],
        cx: &mut Context<Self>,
    ) -> Self {
        let mut editor = Self {
            id,
            syntax,
            placeholder,
            focus: cx.focus_handle().tab_stop(true),
            value: String::new(),
            line_starts: vec![0],
            block_comment_at_line: vec![false],
            selection: 0..0,
            selection_reversed: false,
            marked_range: None,
            preferred_x: None,
            error_line: None,
            ensure_cursor_visible: false,
            drag: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            last_edit: None,
            layout: Rc::new(RefCell::new(LayoutCache::default())),
        };
        editor.rebuild_line_index();
        editor
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    pub fn text(&self) -> &str {
        &self.value
    }

    pub fn line_count(&self) -> usize {
        self.line_starts.len()
    }

    pub fn set_error_line(&mut self, line: Option<usize>, cx: &mut Context<Self>) {
        if self.error_line != line {
            self.error_line = line;
            cx.notify();
        }
    }

    /// 切换工程或从外部刷新时重置内容与历史栈（不触发 Changed）。
    pub fn reset_text(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        self.value = normalize_newlines(&text.into());
        self.selection = 0..0;
        self.selection_reversed = false;
        self.marked_range = None;
        self.preferred_x = None;
        self.error_line = None;
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.last_edit = None;
        {
            let mut cache = self.layout.borrow_mut();
            cache.scroll_x = 0.0;
            cache.scroll_y = 0.0;
        }
        self.rebuild_line_index();
        cx.notify();
    }

    /// 外部同步内容时尽量保留滚动位置（不触发 Changed）。
    pub fn sync_text(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        let clean = normalize_newlines(&text.into());
        if clean == self.value {
            if self.error_line.take().is_some() {
                cx.notify();
            }
            return;
        }
        self.value = clean;
        let len = self.value.len();
        self.selection = self.selection.start.min(len)..self.selection.end.min(len);
        self.marked_range = None;
        self.preferred_x = None;
        self.error_line = None;
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.last_edit = None;
        self.rebuild_line_index();
        cx.notify();
    }

    /// 通过操作按钮替换全部内容（可撤销，并触发 Changed）。
    pub fn replace_all(&mut self, text: &str, cx: &mut Context<Self>) {
        let clean = normalize_newlines(text);
        if clean == self.value {
            return;
        }
        self.record_undo(EditKind::Other);
        self.value = clean;
        self.selection = 0..0;
        self.selection_reversed = false;
        self.marked_range = None;
        self.preferred_x = None;
        {
            let mut cache = self.layout.borrow_mut();
            cache.scroll_x = 0.0;
            cache.scroll_y = 0.0;
        }
        self.ensure_cursor_visible = true;
        self.rebuild_line_index();
        cx.emit(CodeEditorEvent::Changed);
        cx.notify();
    }

    fn rebuild_line_index(&mut self) {
        self.line_starts.clear();
        self.line_starts.push(0);
        for (index, byte) in self.value.bytes().enumerate() {
            if byte == b'\n' {
                self.line_starts.push(index + 1);
            }
        }
        self.block_comment_at_line.clear();
        if self.syntax == CodeSyntax::Glsl {
            self.block_comment_at_line.reserve(self.line_starts.len());
            let mut in_comment = false;
            for line_idx in 0..self.line_starts.len() {
                self.block_comment_at_line.push(in_comment);
                let line = self.line_str(line_idx);
                in_comment = advance_block_comment_state(line, in_comment);
            }
        }
    }

    fn line_range(&self, line_idx: usize) -> Range<usize> {
        let start = self.line_starts[line_idx];
        let end = if line_idx + 1 < self.line_starts.len() {
            self.line_starts[line_idx + 1] - 1
        } else {
            self.value.len()
        };
        start..end
    }

    fn line_str(&self, line_idx: usize) -> &str {
        &self.value[self.line_range(line_idx)]
    }

    fn line_index_for_offset(&self, offset: usize) -> usize {
        let offset = offset.min(self.value.len());
        self.line_starts
            .partition_point(|&start| start <= offset)
            .saturating_sub(1)
    }

    fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selection.start
        } else {
            self.selection.end
        }
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot {
            value: self.value.clone(),
            selection: self.selection.clone(),
            selection_reversed: self.selection_reversed,
        }
    }

    fn record_undo(&mut self, kind: EditKind) {
        let now = Instant::now();
        let merge = matches!(kind, EditKind::Insert | EditKind::Delete)
            && self
                .last_edit
                .is_some_and(|(prev, at)| prev == kind && now.duration_since(at) <= MERGE_WINDOW);
        if !merge {
            if self.undo_stack.len() >= MAX_UNDO {
                self.undo_stack.remove(0);
            }
            self.undo_stack.push(self.snapshot());
        }
        self.redo_stack.clear();
        self.last_edit = Some((kind, now));
    }

    fn undo(&mut self, cx: &mut Context<Self>) {
        let Some(prev) = self.undo_stack.pop() else {
            return;
        };
        self.redo_stack.push(self.snapshot());
        self.value = prev.value;
        self.selection = prev.selection;
        self.selection_reversed = prev.selection_reversed;
        self.marked_range = None;
        self.preferred_x = None;
        self.last_edit = None;
        self.ensure_cursor_visible = true;
        self.rebuild_line_index();
        cx.emit(CodeEditorEvent::Changed);
        cx.notify();
    }

    fn redo(&mut self, cx: &mut Context<Self>) {
        let Some(next) = self.redo_stack.pop() else {
            return;
        };
        self.undo_stack.push(self.snapshot());
        self.value = next.value;
        self.selection = next.selection;
        self.selection_reversed = next.selection_reversed;
        self.marked_range = None;
        self.preferred_x = None;
        self.last_edit = None;
        self.ensure_cursor_visible = true;
        self.rebuild_line_index();
        cx.emit(CodeEditorEvent::Changed);
        cx.notify();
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
        self.ensure_cursor_visible = true;
    }

    fn replace_utf8(
        &mut self,
        range: Range<usize>,
        text: &str,
        kind: EditKind,
        cx: &mut Context<Self>,
    ) {
        let start = clamp_char_boundary(&self.value, range.start);
        let end = clamp_char_boundary(&self.value, range.end.max(start));
        let clean = normalize_newlines(text);
        if start == end && clean.is_empty() {
            return;
        }
        self.record_undo(kind);
        self.value.replace_range(start..end, &clean);
        let next = start + clean.len();
        self.selection = next..next;
        self.selection_reversed = false;
        self.marked_range = None;
        self.preferred_x = None;
        self.ensure_cursor_visible = true;
        self.rebuild_line_index();
        cx.emit(CodeEditorEvent::Changed);
    }

    fn delete_selection_or(&mut self, forward: bool, word: bool, cx: &mut Context<Self>) {
        if self.selection.start != self.selection.end {
            let range = self.selection.clone();
            self.replace_utf8(range, "", EditKind::Delete, cx);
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
            self.replace_utf8(range, "", EditKind::Delete, cx);
        }
    }

    fn insert_newline(&mut self, cx: &mut Context<Self>) {
        let range = self.marked_range.clone().unwrap_or(self.selection.clone());
        let line_idx = self.line_index_for_offset(range.start);
        let line_start = self.line_starts[line_idx];
        let before = &self.value[line_start..range.start];
        let indent_len = before
            .bytes()
            .take_while(|&b| b == b' ' || b == b'\t')
            .count();
        let mut inserted = String::from("\n");
        inserted.push_str(&before[..indent_len]);
        let trimmed = before.trim_end();
        if trimmed.ends_with('{') || (self.syntax == CodeSyntax::Json && trimmed.ends_with('[')) {
            inserted.push_str(self.syntax.indent());
        }
        self.replace_utf8(range, &inserted, EditKind::Other, cx);
    }

    fn indent_lines(&mut self, dedent: bool, cx: &mut Context<Self>) {
        let indent = self.syntax.indent();
        let indent_width = indent.len();
        let has_selection = self.selection.start != self.selection.end;
        if !dedent && !has_selection {
            self.replace_utf8(self.selection.clone(), indent, EditKind::Insert, cx);
            return;
        }
        let start_line = self.line_index_for_offset(self.selection.start);
        let end_offset = if has_selection
            && self.selection.end > self.selection.start
            && self.value.as_bytes().get(self.selection.end - 1) == Some(&b'\n')
        {
            self.selection.end - 1
        } else {
            self.selection.end
        };
        let end_line = self.line_index_for_offset(end_offset);

        let block_start = self.line_starts[start_line];
        let block_end = self.line_range(end_line).end;
        let original = &self.value[block_start..block_end];
        let mut updated =
            String::with_capacity(original.len() + (end_line - start_line + 1) * indent_width);
        let mut first_delta: isize = 0;
        let mut total_delta: isize = 0;

        for (i, line) in original.split('\n').enumerate() {
            if i > 0 {
                updated.push('\n');
            }
            if dedent {
                let remove = if line.starts_with('\t') {
                    1
                } else {
                    line.bytes().take(indent_width).take_while(|&b| b == b' ').count()
                };
                updated.push_str(&line[remove..]);
                let delta = -(remove as isize);
                if i == 0 {
                    first_delta = delta;
                }
                total_delta += delta;
            } else {
                updated.push_str(indent);
                updated.push_str(line);
                let delta = indent_width as isize;
                if i == 0 {
                    first_delta = delta;
                }
                total_delta += delta;
            }
        }
        if updated == original {
            return;
        }
        self.record_undo(EditKind::Other);
        self.value.replace_range(block_start..block_end, &updated);
        let new_start =
            ((self.selection.start as isize + first_delta).max(block_start as isize)) as usize;
        let new_end =
            ((self.selection.end as isize + total_delta).max(new_start as isize)) as usize;
        self.selection = clamp_char_boundary(&self.value, new_start)
            ..clamp_char_boundary(&self.value, new_end);
        self.marked_range = None;
        self.preferred_x = None;
        self.ensure_cursor_visible = true;
        self.rebuild_line_index();
        cx.emit(CodeEditorEvent::Changed);
    }

    fn toggle_line_comment(&mut self, cx: &mut Context<Self>) {
        if self.syntax != CodeSyntax::Glsl {
            return;
        }
        let has_selection = self.selection.start != self.selection.end;
        let start_line = self.line_index_for_offset(self.selection.start);
        let end_offset = if has_selection
            && self.selection.end > self.selection.start
            && self.value.as_bytes().get(self.selection.end - 1) == Some(&b'\n')
        {
            self.selection.end - 1
        } else {
            self.selection.end
        };
        let end_line = self.line_index_for_offset(end_offset);
        let block_start = self.line_starts[start_line];
        let block_end = self.line_range(end_line).end;
        let original = &self.value[block_start..block_end];
        let lines: Vec<&str> = original.split('\n').collect();
        let all_commented = lines
            .iter()
            .filter(|line| !line.trim().is_empty())
            .all(|line| line.trim_start().starts_with("//"));

        let mut updated = String::with_capacity(original.len() + lines.len() * 3);
        for (i, line) in lines.iter().enumerate() {
            if i > 0 {
                updated.push('\n');
            }
            if all_commented {
                let ws = line.len() - line.trim_start().len();
                let rest = &line[ws..];
                updated.push_str(&line[..ws]);
                if let Some(stripped) = rest.strip_prefix("// ") {
                    updated.push_str(stripped);
                } else if let Some(stripped) = rest.strip_prefix("//") {
                    updated.push_str(stripped);
                } else {
                    updated.push_str(rest);
                }
            } else if line.trim().is_empty() {
                updated.push_str(line);
            } else {
                let ws = line.len() - line.trim_start().len();
                updated.push_str(&line[..ws]);
                updated.push_str("// ");
                updated.push_str(&line[ws..]);
            }
        }
        if updated == original {
            return;
        }
        self.record_undo(EditKind::Other);
        self.value.replace_range(block_start..block_end, &updated);
        let end_pos = block_start + updated.len();
        self.selection = if has_selection {
            block_start..end_pos
        } else {
            end_pos..end_pos
        };
        self.selection_reversed = false;
        self.marked_range = None;
        self.preferred_x = None;
        self.ensure_cursor_visible = true;
        self.rebuild_line_index();
        cx.emit(CodeEditorEvent::Changed);
    }

    fn move_vertical(&mut self, delta_lines: isize, keep_anchor: bool) {
        let cursor = self.cursor_offset();
        let current_line = self.line_index_for_offset(cursor);
        let current_start = self.line_starts[current_line];
        let target_x = self
            .preferred_x
            .unwrap_or_else(|| self.x_for_line_offset(current_line, cursor - current_start));
        let target_line = (current_line as isize + delta_lines)
            .clamp(0, (self.line_starts.len() - 1) as isize) as usize;
        if target_line == current_line {
            let edge = if delta_lines < 0 { 0 } else { self.value.len() };
            self.move_to(edge, keep_anchor);
            self.preferred_x = None;
            return;
        }
        let target_col = self.offset_in_line_for_x(target_line, target_x);
        let target_offset = self.line_starts[target_line] + target_col;
        self.move_to(target_offset, keep_anchor);
        self.preferred_x = Some(target_x);
    }

    fn x_for_line_offset(&self, line_idx: usize, rel_offset: usize) -> f32 {
        let cache = self.layout.borrow();
        if let Some((_, shaped)) = cache.visible_lines.iter().find(|(idx, _)| *idx == line_idx) {
            return f32::from(shaped.x_for_index(rel_offset));
        }
        let line = self.line_str(line_idx);
        let prefix = &line[..clamp_char_boundary(line, rel_offset)];
        visual_columns(prefix) as f32 * cache.char_width
    }

    fn offset_in_line_for_x(&self, line_idx: usize, x: f32) -> usize {
        let cache = self.layout.borrow();
        if let Some((_, shaped)) = cache.visible_lines.iter().find(|(idx, _)| *idx == line_idx) {
            return clamp_char_boundary(
                self.line_str(line_idx),
                shaped.closest_index_for_x(px(x.max(0.0))),
            );
        }
        let line = self.line_str(line_idx);
        let target_cols = (x.max(0.0) / cache.char_width.max(1.0)).round() as usize;
        let mut cols = 0usize;
        for (idx, ch) in line.char_indices() {
            if cols >= target_cols {
                return idx;
            }
            cols += char_visual_width(ch);
        }
        line.len()
    }

    fn index_for_mouse_position(&self, position: Point<Pixels>) -> usize {
        let cache = self.layout.borrow();
        let rel_y =
            f32::from(position.y - cache.bounds.origin.y) - cache.content_top + cache.scroll_y;
        let line_idx = if rel_y < 0.0 {
            0
        } else {
            ((rel_y / cache.line_height.max(1.0)).floor() as usize)
                .min(self.line_starts.len().saturating_sub(1))
        };
        let local_x =
            (f32::from(position.x - cache.bounds.origin.x) - cache.content_left + cache.scroll_x)
                .max(0.0);
        let rel_col = if let Some((_, shaped)) = cache
            .visible_lines
            .iter()
            .find(|(idx, _)| *idx == line_idx)
        {
            clamp_char_boundary(
                self.line_str(line_idx),
                shaped.closest_index_for_x(px(local_x)),
            )
        } else {
            drop(cache);
            return self.line_starts[line_idx] + self.offset_in_line_for_x(line_idx, local_x);
        };
        self.line_starts[line_idx] + rel_col
    }

    fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        let ctrl = (modifiers.control || modifiers.platform) && !modifiers.alt;

        if ctrl {
            match key {
                "s" | "o" | "n" => return,
                "enter" => {
                    cx.emit(CodeEditorEvent::ApplyNow);
                }
                "a" => {
                    self.selection = 0..self.value.len();
                    self.selection_reversed = false;
                    self.marked_range = None;
                    self.preferred_x = None;
                }
                "c" => {
                    if self.selection.start != self.selection.end {
                        cx.write_to_clipboard(ClipboardItem::new_string(
                            self.value[self.selection.clone()].to_owned(),
                        ));
                    } else {
                        let line_idx = self.line_index_for_offset(self.cursor_offset());
                        let mut line = self.line_str(line_idx).to_owned();
                        line.push('\n');
                        cx.write_to_clipboard(ClipboardItem::new_string(line));
                    }
                }
                "x" => {
                    if self.selection.start != self.selection.end {
                        let copied = self.value[self.selection.clone()].to_owned();
                        cx.write_to_clipboard(ClipboardItem::new_string(copied));
                        self.delete_selection_or(false, false, cx);
                    }
                }
                "v" => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                        let range = self.marked_range.clone().unwrap_or(self.selection.clone());
                        self.replace_utf8(range, &text, EditKind::Other, cx);
                    }
                }
                "z" if modifiers.shift => self.redo(cx),
                "z" => self.undo(cx),
                "y" => self.redo(cx),
                "/" => self.toggle_line_comment(cx),
                "backspace" => self.delete_selection_or(false, true, cx),
                "delete" => self.delete_selection_or(true, true, cx),
                "left" => {
                    let target = prev_word_boundary(&self.value, self.cursor_offset());
                    self.move_to(target, modifiers.shift);
                    self.preferred_x = None;
                }
                "right" => {
                    let target = next_word_boundary(&self.value, self.cursor_offset());
                    self.move_to(target, modifiers.shift);
                    self.preferred_x = None;
                }
                "home" => {
                    self.move_to(0, modifiers.shift);
                    self.preferred_x = None;
                }
                "end" => {
                    self.move_to(self.value.len(), modifiers.shift);
                    self.preferred_x = None;
                }
                _ => return,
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
            "backspace" => self.delete_selection_or(false, false, cx),
            "delete" => self.delete_selection_or(true, false, cx),
            "enter" => self.insert_newline(cx),
            "tab" => self.indent_lines(modifiers.shift, cx),
            "left" => {
                if !modifiers.shift && self.selection.start != self.selection.end {
                    self.move_to(self.selection.start, false);
                } else {
                    let target = prev_char_boundary(&self.value, self.cursor_offset())
                        .unwrap_or(self.cursor_offset());
                    self.move_to(target, modifiers.shift);
                }
                self.preferred_x = None;
            }
            "right" => {
                if !modifiers.shift && self.selection.start != self.selection.end {
                    self.move_to(self.selection.end, false);
                } else {
                    let target = next_char_boundary(&self.value, self.cursor_offset())
                        .unwrap_or(self.cursor_offset());
                    self.move_to(target, modifiers.shift);
                }
                self.preferred_x = None;
            }
            "up" => self.move_vertical(-1, modifiers.shift),
            "down" => self.move_vertical(1, modifiers.shift),
            "pageup" => {
                let page = self.visible_line_count().max(1) as isize;
                self.move_vertical(-page, modifiers.shift);
            }
            "pagedown" => {
                let page = self.visible_line_count().max(1) as isize;
                self.move_vertical(page, modifiers.shift);
            }
            "home" => {
                let line_idx = self.line_index_for_offset(self.cursor_offset());
                let line_start = self.line_starts[line_idx];
                let line = self.line_str(line_idx);
                let first_non_ws = line_start + (line.len() - line.trim_start().len());
                let target = if self.cursor_offset() == first_non_ws {
                    line_start
                } else {
                    first_non_ws
                };
                self.move_to(target, modifiers.shift);
                self.preferred_x = None;
            }
            "end" => {
                let line_idx = self.line_index_for_offset(self.cursor_offset());
                let target = self.line_range(line_idx).end;
                self.move_to(target, modifiers.shift);
                self.preferred_x = None;
            }
            "escape" => {
                if self.selection.start != self.selection.end {
                    let cursor = self.cursor_offset();
                    self.move_to(cursor, false);
                    self.preferred_x = None;
                } else {
                    return;
                }
            }
            _ => return,
        }
        window.prevent_default();
        cx.stop_propagation();
        cx.notify();
    }

    fn visible_line_count(&self) -> usize {
        let cache = self.layout.borrow();
        let height = f32::from(cache.bounds.size.height) - cache.content_top * 2.0;
        (height / cache.line_height.max(1.0)).floor().max(1.0) as usize
    }

    fn handle_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus);
        let scrollbar_hit = {
            let cache = self.layout.borrow();
            cache
                .scrollbar_track
                .filter(|track| track.contains(&event.position))
                .map(|track| (track, cache.scrollbar_thumb, cache.scroll_y, cache.max_scroll_y))
        };
        if let Some((track, thumb, scroll_y, max_scroll_y)) = scrollbar_hit {
            if let Some(thumb) = thumb
                && thumb.contains(&event.position)
            {
                self.drag = Some(DragMode::Scrollbar {
                    origin_y: f32::from(event.position.y),
                    initial_scroll_y: scroll_y,
                });
            } else if max_scroll_y > 0.0 {
                let track_h = f32::from(track.size.height).max(1.0);
                let ratio =
                    (f32::from(event.position.y - track.origin.y) / track_h).clamp(0.0, 1.0);
                self.layout.borrow_mut().scroll_y = ratio * max_scroll_y;
                self.drag = Some(DragMode::Scrollbar {
                    origin_y: f32::from(event.position.y),
                    initial_scroll_y: ratio * max_scroll_y,
                });
            }
            cx.stop_propagation();
            cx.notify();
            return;
        }

        let offset = self.index_for_mouse_position(event.position);
        if event.click_count >= 3 {
            let line_idx = self.line_index_for_offset(offset);
            let start = self.line_starts[line_idx];
            let end = if line_idx + 1 < self.line_starts.len() {
                self.line_starts[line_idx + 1]
            } else {
                self.value.len()
            };
            self.selection = start..end;
            self.selection_reversed = false;
            self.marked_range = None;
            self.preferred_x = None;
            self.drag = None;
        } else if event.click_count == 2 {
            let range = word_range_at(&self.value, offset);
            self.selection = range;
            self.selection_reversed = false;
            self.marked_range = None;
            self.preferred_x = None;
            self.drag = None;
        } else {
            self.move_to(offset, event.modifiers.shift);
            self.preferred_x = None;
            self.drag = Some(DragMode::Select);
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn handle_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(mode) = self.drag else {
            return;
        };
        if !event.dragging() {
            self.drag = None;
            return;
        }
        match mode {
            DragMode::Select => {
                let offset = self.index_for_mouse_position(event.position);
                self.move_to(offset, true);
                self.preferred_x = None;
            }
            DragMode::Scrollbar {
                origin_y,
                initial_scroll_y,
            } => {
                let mut cache = self.layout.borrow_mut();
                if let (Some(track), Some(thumb)) = (cache.scrollbar_track, cache.scrollbar_thumb) {
                    let travel = f32::from(track.size.height - thumb.size.height).max(1.0);
                    let delta = f32::from(event.position.y) - origin_y;
                    cache.scroll_y = (initial_scroll_y + delta / travel * cache.max_scroll_y)
                        .clamp(0.0, cache.max_scroll_y);
                }
            }
        }
        cx.notify();
    }

    fn handle_mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.drag = None;
    }

    fn handle_scroll_wheel(
        &mut self,
        event: &ScrollWheelEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let delta = event.delta.pixel_delta(px(36.0));
        let mut cache = self.layout.borrow_mut();
        if event.modifiers.shift && delta.y != px(0.0) {
            cache.scroll_x = (cache.scroll_x - f32::from(delta.y)).clamp(0.0, cache.max_scroll_x);
        } else {
            if delta.y != px(0.0) {
                cache.scroll_y =
                    (cache.scroll_y - f32::from(delta.y)).clamp(0.0, cache.max_scroll_y);
            }
            if delta.x != px(0.0) {
                cache.scroll_x =
                    (cache.scroll_x - f32::from(delta.x)).clamp(0.0, cache.max_scroll_x);
            }
        }
        window.prevent_default();
        cx.stop_propagation();
        cx.notify();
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

impl EntityInputHandler for CodeEditor {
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
        let kind = if text.len() <= 4 && !text.contains('\n') {
            EditKind::Insert
        } else {
            EditKind::Other
        };
        self.replace_utf8(range, text, kind, cx);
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
        let clean = normalize_newlines(new_text);
        self.record_undo(EditKind::Insert);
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
        self.preferred_x = None;
        self.ensure_cursor_visible = true;
        self.rebuild_line_index();
        cx.emit(CodeEditorEvent::Changed);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        element_bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.range_from_utf16(&range_utf16);
        let line_idx = self.line_index_for_offset(range.start);
        let line_start = self.line_starts[line_idx];
        let cache = self.layout.borrow();
        let y = f32::from(cache.bounds.origin.y)
            + cache.content_top
            + line_idx as f32 * cache.line_height
            - cache.scroll_y;
        let rel_start = range.start.saturating_sub(line_start);
        let rel_end = range
            .end
            .saturating_sub(line_start)
            .min(self.line_str(line_idx).len());
        let (sx, ex) = if let Some((_, shaped)) = cache
            .visible_lines
            .iter()
            .find(|(idx, _)| *idx == line_idx)
        {
            (
                f32::from(shaped.x_for_index(rel_start)) - cache.scroll_x,
                f32::from(shaped.x_for_index(rel_end)) - cache.scroll_x,
            )
        } else {
            (0.0, 2.0)
        };
        Some(Bounds::new(
            point(
                cache.bounds.origin.x + px(cache.content_left + sx.max(0.0)),
                px(y.max(f32::from(element_bounds.origin.y))),
            ),
            size(px((ex - sx).max(2.0)), px(cache.line_height)),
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

impl Render for CodeEditor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus.is_focused(window);
        let focus = self.focus.clone();
        let entity = cx.entity().clone();
        let layout = self.layout.clone();
        let syntax = self.syntax;
        let placeholder = self.placeholder;
        let value = self.value.clone();
        let line_starts = self.line_starts.clone();
        let block_comments = self.block_comment_at_line.clone();
        let selection = self.selection.clone();
        let cursor = self.cursor_offset();
        let cursor_line = self.line_index_for_offset(cursor);
        let marked = self.marked_range.clone();
        let error_line = self.error_line;
        let ensure_visible = std::mem::take(&mut self.ensure_cursor_visible);

        div()
            .id(self.id)
            .track_focus(&self.focus)
            .flex_1()
            .min_w_0()
            .min_h_0()
            .size_full()
            .bg(rgb(theme::CANVAS))
            .cursor(CursorStyle::IBeam)
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, cx.listener(Self::handle_mouse_down))
            .on_mouse_move(cx.listener(Self::handle_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::handle_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::handle_mouse_up))
            .on_scroll_wheel(cx.listener(Self::handle_scroll_wheel))
            .on_key_down(cx.listener(Self::handle_key_down))
            .child(
                canvas(
                    |bounds, _, _| bounds,
                    move |bounds, _, window, cx| {
                        window.handle_input(
                            &focus,
                            ElementInputHandler::new(bounds, entity.clone()),
                            cx,
                        );

                        let font_size = ui(12.0);
                        let line_height = scaled(19.0);
                        let content_top = scaled(8.0);
                        let line_count = line_starts.len().max(1);
                        let digits = line_count.to_string().len().max(3);
                        let mono_font = font(theme::MONO);
                        let sample_run = [TextRun {
                            len: 1,
                            font: mono_font.clone(),
                            color: rgb(theme::MUTED).into(),
                            background_color: None,
                            underline: None,
                            strikethrough: None,
                        }];
                        let char_width = f32::from(
                            window
                                .text_system()
                                .shape_line("0".into(), font_size, &sample_run, None)
                                .width,
                        )
                        .max(6.0);
                        let gutter_width =
                            (digits as f32 * char_width + scaled(22.0)).max(scaled(44.0));
                        let code_pad_left = scaled(10.0);
                        let content_left = gutter_width + code_pad_left;
                        let view_width = f32::from(bounds.size.width).max(1.0);
                        let view_height = f32::from(bounds.size.height).max(1.0);
                        let code_view_width =
                            (view_width - content_left - SCROLLBAR_WIDTH - scaled(6.0)).max(1.0);
                        let total_height =
                            line_count as f32 * line_height + content_top * 2.0 + line_height;
                        let max_scroll_y = (total_height - view_height).max(0.0);

                        let max_cols = line_starts
                            .iter()
                            .enumerate()
                            .map(|(idx, &start)| {
                                let end = if idx + 1 < line_starts.len() {
                                    line_starts[idx + 1] - 1
                                } else {
                                    value.len()
                                };
                                visual_columns(&value[start..end])
                            })
                            .max()
                            .unwrap_or(0);
                        let content_width = max_cols as f32 * char_width + scaled(32.0);
                        let max_scroll_x = (content_width - code_view_width).max(0.0);

                        let mut cache = layout.borrow_mut();
                        cache.bounds = bounds;
                        cache.gutter_width = gutter_width;
                        cache.content_left = content_left;
                        cache.content_top = content_top;
                        cache.line_height = line_height;
                        cache.char_width = char_width;
                        cache.max_scroll_y = max_scroll_y;
                        cache.max_scroll_x = max_scroll_x;
                        cache.scroll_y = cache.scroll_y.clamp(0.0, max_scroll_y);
                        cache.scroll_x = cache.scroll_x.clamp(0.0, max_scroll_x);

                        if ensure_visible {
                            let cursor_y_top = cursor_line as f32 * line_height;
                            let cursor_y_bottom = cursor_y_top + line_height;
                            let visible_top = cache.scroll_y;
                            let visible_bottom = cache.scroll_y + view_height - content_top * 2.0;
                            if cursor_y_top < visible_top {
                                cache.scroll_y = cursor_y_top.clamp(0.0, max_scroll_y);
                            } else if cursor_y_bottom > visible_bottom {
                                cache.scroll_y = (cursor_y_bottom - (view_height - content_top * 2.0))
                                    .clamp(0.0, max_scroll_y);
                            }

                            let line_start = line_starts[cursor_line];
                            let line_end = if cursor_line + 1 < line_starts.len() {
                                line_starts[cursor_line + 1] - 1
                            } else {
                                value.len()
                            };
                            let rel_cursor =
                                cursor.saturating_sub(line_start).min(line_end - line_start);
                            let line_text = &value[line_start..line_end];
                            let cursor_x = if line_text.is_empty() {
                                0.0
                            } else {
                                let runs = highlight_line_runs(
                                    syntax,
                                    line_text,
                                    block_comments.get(cursor_line).copied().unwrap_or(false),
                                    &mono_font,
                                    None,
                                );
                                f32::from(
                                    window
                                        .text_system()
                                        .shape_line(
                                            line_text.to_owned().into(),
                                            font_size,
                                            &runs,
                                            None,
                                        )
                                        .x_for_index(rel_cursor),
                                )
                            };
                            if cursor_x - cache.scroll_x > code_view_width - scaled(16.0) {
                                cache.scroll_x = (cursor_x - code_view_width + scaled(28.0))
                                    .clamp(0.0, max_scroll_x);
                            } else if cursor_x < cache.scroll_x {
                                cache.scroll_x = (cursor_x - scaled(16.0)).clamp(0.0, max_scroll_x);
                            }
                        }

                        let scroll_x = cache.scroll_x;
                        let scroll_y = cache.scroll_y;

                        let gutter_bounds = Bounds::new(
                            bounds.origin,
                            size(px(gutter_width), bounds.size.height),
                        );
                        rect(window, gutter_bounds, 0.0, tone(theme::CARD, 0.55));
                        let divider = Bounds::new(
                            point(bounds.origin.x + px(gutter_width - 1.0), bounds.origin.y),
                            size(px(1.0), bounds.size.height),
                        );
                        rect(window, divider, 0.0, rgb(theme::BORDER).into());

                        let first_line = ((scroll_y - content_top) / line_height)
                            .floor()
                            .max(0.0) as usize;
                        let last_line = (((scroll_y + view_height - content_top) / line_height)
                            .ceil()
                            .max(0.0) as usize)
                            .min(line_count - 1);

                        cache.visible_lines.clear();

                        let is_empty = value.is_empty();
                        if is_empty {
                            for (idx, line) in placeholder.iter().enumerate() {
                                let y = f32::from(bounds.origin.y)
                                    + content_top
                                    + idx as f32 * line_height;
                                if y + line_height > f32::from(bounds.origin.y) + view_height {
                                    break;
                                }
                                let run = [TextRun {
                                    len: line.len(),
                                    font: mono_font.clone(),
                                    color: tone(theme::MUTED, 0.45),
                                    background_color: None,
                                    underline: None,
                                    strikethrough: None,
                                }];
                                let shaped = window.text_system().shape_line(
                                    (*line).into(),
                                    font_size,
                                    &run,
                                    None,
                                );
                                let _ = shaped.paint(
                                    point(bounds.origin.x + px(content_left), px(y)),
                                    px(line_height),
                                    window,
                                    cx,
                                );
                            }
                        }

                        let code_clip_right =
                            f32::from(bounds.origin.x) + view_width - SCROLLBAR_WIDTH;
                        for line_idx in first_line..=last_line {
                            let y = f32::from(bounds.origin.y)
                                + content_top
                                + line_idx as f32 * line_height
                                - scroll_y;
                            let is_error = error_line == Some(line_idx + 1);
                            let is_current = focused && line_idx == cursor_line;

                            if is_error {
                                let row_bounds = Bounds::new(
                                    point(bounds.origin.x, px(y)),
                                    size(bounds.size.width, px(line_height)),
                                );
                                rect(window, row_bounds, 0.0, tone(theme::ERROR, 0.14));
                            } else if is_current {
                                let row_bounds = Bounds::new(
                                    point(bounds.origin.x + px(gutter_width), px(y)),
                                    size(
                                        px((view_width - gutter_width).max(0.0)),
                                        px(line_height),
                                    ),
                                );
                                rect(window, row_bounds, 0.0, tone(theme::WHITE, 0.035));
                            }

                            let number_text: SharedString = (line_idx + 1).to_string().into();
                            let number_color = if is_error {
                                rgb(theme::ERROR).into()
                            } else if is_current {
                                rgb(theme::BRIGHT).into()
                            } else {
                                tone(theme::MUTED, 0.58)
                            };
                            let number_run = [TextRun {
                                len: number_text.len(),
                                font: mono_font.clone(),
                                color: number_color,
                                background_color: None,
                                underline: None,
                                strikethrough: None,
                            }];
                            let shaped_num = window.text_system().shape_line(
                                number_text,
                                font_size,
                                &number_run,
                                None,
                            );
                            let num_x = f32::from(bounds.origin.x)
                                + gutter_width
                                - scaled(10.0)
                                - f32::from(shaped_num.width);
                            let _ = shaped_num.paint(
                                point(px(num_x), px(y)),
                                px(line_height),
                                window,
                                cx,
                            );

                            let line_start = line_starts[line_idx];
                            let line_end = if line_idx + 1 < line_starts.len() {
                                line_starts[line_idx + 1] - 1
                            } else {
                                value.len()
                            };
                            let line_text = &value[line_start..line_end];

                            let local_marked = marked.as_ref().and_then(|range| {
                                let start = range.start.max(line_start);
                                let end = range.end.min(line_end);
                                (start < end).then_some((start - line_start)..(end - line_start))
                            });

                            let shaped_line = if !line_text.is_empty() {
                                let runs = highlight_line_runs(
                                    syntax,
                                    line_text,
                                    block_comments.get(line_idx).copied().unwrap_or(false),
                                    &mono_font,
                                    local_marked,
                                );
                                let shaped = window.text_system().shape_line(
                                    line_text.to_owned().into(),
                                    font_size,
                                    &runs,
                                    None,
                                );
                                cache.visible_lines.push((line_idx, shaped.clone()));
                                Some(shaped)
                            } else {
                                None
                            };

                            if selection.start != selection.end {
                                let line_sel_end_limit = if line_idx + 1 < line_starts.len() {
                                    line_starts[line_idx + 1]
                                } else {
                                    value.len()
                                };
                                let sel_start = selection.start.max(line_start);
                                let sel_end = selection.end.min(line_sel_end_limit);
                                if sel_start < sel_end {
                                    let rel_start = sel_start - line_start;
                                    let spans_newline = sel_end > line_end;
                                    let rel_end = sel_end.min(line_end) - line_start;
                                    let sx = shaped_line
                                        .as_ref()
                                        .map_or(0.0, |s| f32::from(s.x_for_index(rel_start)));
                                    let mut ex = shaped_line
                                        .as_ref()
                                        .map_or(0.0, |s| f32::from(s.x_for_index(rel_end)));
                                    if spans_newline {
                                        ex += char_width * 0.7;
                                    }
                                    let left =
                                        (f32::from(bounds.origin.x) + content_left + sx - scroll_x)
                                            .max(f32::from(bounds.origin.x) + gutter_width);
                                    let right =
                                        (f32::from(bounds.origin.x) + content_left + ex - scroll_x)
                                            .min(code_clip_right);
                                    if right > left {
                                        let sel_bounds = Bounds::new(
                                            point(px(left), px(y)),
                                            size(px(right - left), px(line_height)),
                                        );
                                        rect(
                                            window,
                                            sel_bounds,
                                            2.0,
                                            tone(theme::BLUE, if focused { 0.42 } else { 0.22 }),
                                        );
                                    }
                                }
                            }

                            if let Some(shaped) = &shaped_line {
                                let text_origin = point(
                                    bounds.origin.x + px(content_left - scroll_x),
                                    px(y),
                                );
                                let _ = shaped.paint(text_origin, px(line_height), window, cx);
                            }

                            if focused && line_idx == cursor_line && selection.start == selection.end
                            {
                                let rel_cursor =
                                    cursor.saturating_sub(line_start).min(line_text.len());
                                let caret_offset = shaped_line
                                    .as_ref()
                                    .map_or(0.0, |s| f32::from(s.x_for_index(rel_cursor)));
                                let caret_x = f32::from(bounds.origin.x) + content_left
                                    + caret_offset
                                    - scroll_x;
                                if caret_x >= f32::from(bounds.origin.x) + gutter_width
                                    && caret_x <= code_clip_right
                                {
                                    let caret_bounds = Bounds::new(
                                        point(px(caret_x), px(y + scaled(1.5))),
                                        size(px(1.6), px(line_height - scaled(3.0))),
                                    );
                                    rect(window, caret_bounds, 0.5, rgb(theme::BRIGHT).into());
                                }
                            }
                        }

                        if scroll_x > 0.0 {
                            rect(window, gutter_bounds, 0.0, rgb(theme::CARD).into());
                            rect(window, divider, 0.0, rgb(theme::BORDER).into());
                            for line_idx in first_line..=last_line {
                                let y = f32::from(bounds.origin.y)
                                    + content_top
                                    + line_idx as f32 * line_height
                                    - scroll_y;
                                let is_error = error_line == Some(line_idx + 1);
                                let is_current = focused && line_idx == cursor_line;
                                if is_error {
                                    let row_bounds = Bounds::new(
                                        point(bounds.origin.x, px(y)),
                                        size(px(gutter_width - 1.0), px(line_height)),
                                    );
                                    rect(window, row_bounds, 0.0, tone(theme::ERROR, 0.14));
                                }
                                let number_text: SharedString = (line_idx + 1).to_string().into();
                                let number_color = if is_error {
                                    rgb(theme::ERROR).into()
                                } else if is_current {
                                    rgb(theme::BRIGHT).into()
                                } else {
                                    tone(theme::MUTED, 0.58)
                                };
                                let number_run = [TextRun {
                                    len: number_text.len(),
                                    font: mono_font.clone(),
                                    color: number_color,
                                    background_color: None,
                                    underline: None,
                                    strikethrough: None,
                                }];
                                let shaped_num = window.text_system().shape_line(
                                    number_text,
                                    font_size,
                                    &number_run,
                                    None,
                                );
                                let num_x = f32::from(bounds.origin.x)
                                    + gutter_width
                                    - scaled(10.0)
                                    - f32::from(shaped_num.width);
                                let _ = shaped_num.paint(
                                    point(px(num_x), px(y)),
                                    px(line_height),
                                    window,
                                    cx,
                                );
                            }
                        }

                        if max_scroll_y > 0.5 {
                            let track = Bounds::new(
                                point(
                                    bounds.origin.x + px(view_width - SCROLLBAR_WIDTH - scaled(2.0)),
                                    bounds.origin.y + px(scaled(4.0)),
                                ),
                                size(
                                    px(SCROLLBAR_WIDTH),
                                    px((view_height - scaled(8.0)).max(1.0)),
                                ),
                            );
                            let track_h = f32::from(track.size.height);
                            let thumb_h = (track_h * (view_height / total_height))
                                .clamp(scaled(24.0), track_h);
                            let thumb_y = f32::from(track.origin.y)
                                + (scroll_y / max_scroll_y) * (track_h - thumb_h);
                            let thumb = Bounds::new(
                                point(track.origin.x + px(scaled(1.5)), px(thumb_y)),
                                size(px(SCROLLBAR_WIDTH - scaled(3.0)), px(thumb_h)),
                            );
                            rect(window, thumb, scaled(2.5), tone(theme::MUTED, 0.32));
                            cache.scrollbar_track = Some(track);
                            cache.scrollbar_thumb = Some(thumb);
                        } else {
                            cache.scrollbar_track = None;
                            cache.scrollbar_thumb = None;
                        }
                    },
                )
                .size_full(),
            )
    }
}

fn normalize_newlines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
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

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

fn prev_word_boundary(text: &str, offset: usize) -> usize {
    let mut index = clamp_char_boundary(text, offset);
    while let Some(prev) = prev_char_boundary(text, index) {
        let ch = text[prev..index].chars().next().unwrap();
        if !ch.is_whitespace() {
            break;
        }
        index = prev;
        if ch == '\n' {
            return index;
        }
    }
    let Some(prev) = prev_char_boundary(text, index) else {
        return 0;
    };
    let word = is_word_char(text[prev..index].chars().next().unwrap());
    index = prev;
    while let Some(prev) = prev_char_boundary(text, index) {
        let ch = text[prev..index].chars().next().unwrap();
        if ch.is_whitespace() || is_word_char(ch) != word {
            break;
        }
        index = prev;
    }
    index
}

fn next_word_boundary(text: &str, offset: usize) -> usize {
    let mut index = clamp_char_boundary(text, offset);
    let len = text.len();
    if index >= len {
        return len;
    }
    let first = text[index..].chars().next().unwrap();
    if first == '\n' {
        return index + 1;
    }
    if first.is_whitespace() {
        while index < len {
            let ch = text[index..].chars().next().unwrap();
            if !ch.is_whitespace() || ch == '\n' {
                break;
            }
            index += ch.len_utf8();
        }
        return index;
    }
    let word = is_word_char(first);
    while index < len {
        let ch = text[index..].chars().next().unwrap();
        if ch.is_whitespace() || is_word_char(ch) != word {
            break;
        }
        index += ch.len_utf8();
    }
    index
}

fn word_range_at(text: &str, offset: usize) -> Range<usize> {
    let offset = clamp_char_boundary(text, offset);
    if text.is_empty() {
        return 0..0;
    }
    let probe = if offset < text.len() && text.as_bytes()[offset] != b'\n' {
        offset
    } else if let Some(prev) = prev_char_boundary(text, offset) {
        prev
    } else {
        return 0..0;
    };
    let ch = text[probe..].chars().next().unwrap();
    if ch == '\n' {
        return probe..probe;
    }
    let classify = |c: char| -> u8 {
        if is_word_char(c) {
            1
        } else if c.is_whitespace() && c != '\n' {
            2
        } else {
            3
        }
    };
    let kind = classify(ch);
    let mut start = probe;
    while let Some(prev) = prev_char_boundary(text, start) {
        let c = text[prev..start].chars().next().unwrap();
        if c == '\n' || classify(c) != kind {
            break;
        }
        start = prev;
    }
    let mut end = probe + ch.len_utf8();
    while end < text.len() {
        let c = text[end..].chars().next().unwrap();
        if c == '\n' || classify(c) != kind {
            break;
        }
        end += c.len_utf8();
    }
    start..end
}

fn char_visual_width(ch: char) -> usize {
    if ch == '\t' {
        4
    } else if ch.is_ascii() {
        1
    } else {
        2
    }
}

fn visual_columns(text: &str) -> usize {
    text.chars().map(char_visual_width).sum()
}

fn advance_block_comment_state(line: &str, mut in_comment: bool) -> bool {
    let bytes = line.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if in_comment {
            if i + 1 < bytes.len() && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                in_comment = false;
                i += 2;
            } else {
                i += 1;
            }
        } else if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            break;
        } else if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            in_comment = true;
            i += 2;
        } else {
            i += 1;
        }
    }
    in_comment
}

fn highlight_line_runs(
    syntax: CodeSyntax,
    line: &str,
    in_block_comment: bool,
    mono: &gpui::Font,
    marked: Option<Range<usize>>,
) -> Vec<TextRun> {
    let spans = match syntax {
        CodeSyntax::Glsl => highlight_glsl_spans(line, in_block_comment),
        CodeSyntax::Json => highlight_json_spans(line),
    };
    spans_to_runs(spans, line.len(), mono, marked)
}

fn highlight_json_spans(line: &str) -> Vec<(usize, u32)> {
    let mut spans: Vec<(usize, u32)> = Vec::new();
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        let b = bytes[i];
        if b == b'"' {
            let start = i;
            i += 1;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                } else if bytes[i] == b'"' {
                    i += 1;
                    break;
                } else {
                    let ch = line[i..].chars().next().unwrap();
                    i += ch.len_utf8();
                }
            }
            let mut lookahead = i;
            while lookahead < len && bytes[lookahead].is_ascii_whitespace() {
                lookahead += 1;
            }
            let is_key = lookahead < len && bytes[lookahead] == b':';
            let color = if is_key {
                SYN_JSON_KEY
            } else {
                SYN_JSON_STRING
            };
            push_span(&mut spans, i - start, color);
            continue;
        }
        if b.is_ascii_digit() || (b == b'-' && i + 1 < len && bytes[i + 1].is_ascii_digit()) {
            let start = i;
            i += 1;
            while i < len
                && (bytes[i].is_ascii_digit()
                    || matches!(bytes[i], b'.' | b'e' | b'E')
                    || ((bytes[i] == b'+' || bytes[i] == b'-')
                        && matches!(bytes[i - 1], b'e' | b'E')))
            {
                i += 1;
            }
            push_span(&mut spans, i - start, SYN_NUMBER);
            continue;
        }
        if b.is_ascii_alphabetic() {
            let start = i;
            i += 1;
            while i < len && bytes[i].is_ascii_alphanumeric() {
                i += 1;
            }
            let word = &line[start..i];
            let color = if matches!(word, "true" | "false" | "null") {
                SYN_KEYWORD
            } else {
                theme::ERROR
            };
            push_span(&mut spans, i - start, color);
            continue;
        }
        if b.is_ascii_whitespace() {
            let start = i;
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            push_span(&mut spans, i - start, theme::BRIGHT);
            continue;
        }
        if !b.is_ascii() {
            let ch = line[i..].chars().next().unwrap();
            push_span(&mut spans, ch.len_utf8(), theme::BRIGHT);
            i += ch.len_utf8();
            continue;
        }
        push_span(&mut spans, 1, SYN_PUNCT);
        i += 1;
    }
    spans
}

fn highlight_glsl_spans(line: &str, mut in_block_comment: bool) -> Vec<(usize, u32)> {
    let mut spans: Vec<(usize, u32)> = Vec::new();
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    if !in_block_comment && line.trim_start().starts_with('#') {
        spans.push((len, SYN_PREPROC));
        return spans;
    }

    while i < len {
        if in_block_comment {
            let start = i;
            while i < len {
                if i + 1 < len && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    i += 2;
                    in_block_comment = false;
                    break;
                }
                i += 1;
            }
            push_span(&mut spans, i - start, SYN_COMMENT);
            continue;
        }
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            push_span(&mut spans, len - i, SYN_COMMENT);
            break;
        }
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            let start = i;
            i += 2;
            in_block_comment = true;
            while i < len {
                if i + 1 < len && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    i += 2;
                    in_block_comment = false;
                    break;
                }
                i += 1;
            }
            push_span(&mut spans, i - start, SYN_COMMENT);
            continue;
        }
        let b = bytes[i];
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            i += 1;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = &line[start..i];
            let color = classify_glsl_ident(word);
            push_span(&mut spans, i - start, color);
            continue;
        }
        if b.is_ascii_digit() || (b == b'.' && i + 1 < len && bytes[i + 1].is_ascii_digit()) {
            let start = i;
            i += 1;
            while i < len
                && (bytes[i].is_ascii_alphanumeric()
                    || bytes[i] == b'.'
                    || ((bytes[i] == b'+' || bytes[i] == b'-')
                        && matches!(bytes[i - 1], b'e' | b'E')))
            {
                i += 1;
            }
            push_span(&mut spans, i - start, SYN_NUMBER);
            continue;
        }
        if b.is_ascii_whitespace() {
            let start = i;
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            push_span(&mut spans, i - start, theme::BRIGHT);
            continue;
        }
        if !b.is_ascii() {
            let ch = line[i..].chars().next().unwrap();
            push_span(&mut spans, ch.len_utf8(), theme::BRIGHT);
            i += ch.len_utf8();
            continue;
        }
        push_span(&mut spans, 1, SYN_PUNCT);
        i += 1;
    }
    spans
}

fn spans_to_runs(
    spans: Vec<(usize, u32)>,
    len: usize,
    mono: &gpui::Font,
    marked: Option<Range<usize>>,
) -> Vec<TextRun> {
    let Some(marked) = marked.filter(|r| r.start < r.end && r.end <= len) else {
        return spans
            .into_iter()
            .map(|(span_len, color)| TextRun {
                len: span_len,
                font: mono.clone(),
                color: rgb(color).into(),
                background_color: None,
                underline: None,
                strikethrough: None,
            })
            .collect();
    };

    let underline = Some(UnderlineStyle {
        thickness: px(1.0),
        color: Some(rgb(theme::BLUE_TEXT).into()),
        wavy: false,
    });
    let mut runs = Vec::with_capacity(spans.len() + 2);
    let mut cursor = 0usize;
    for (span_len, color) in spans {
        let span_end = cursor + span_len;
        let mut pos = cursor;
        if pos < marked.start && marked.start < span_end {
            runs.push(TextRun {
                len: marked.start - pos,
                font: mono.clone(),
                color: rgb(color).into(),
                background_color: None,
                underline: None,
                strikethrough: None,
            });
            pos = marked.start;
        }
        let overlap_end = span_end.min(marked.end);
        if pos < overlap_end && pos >= marked.start {
            runs.push(TextRun {
                len: overlap_end - pos,
                font: mono.clone(),
                color: rgb(color).into(),
                background_color: None,
                underline,
                strikethrough: None,
            });
            pos = overlap_end;
        }
        if pos < span_end {
            runs.push(TextRun {
                len: span_end - pos,
                font: mono.clone(),
                color: rgb(color).into(),
                background_color: None,
                underline: None,
                strikethrough: None,
            });
        }
        cursor = span_end;
    }
    runs
}

fn push_span(spans: &mut Vec<(usize, u32)>, len: usize, color: u32) {
    if len == 0 {
        return;
    }
    if let Some((last_len, last_color)) = spans.last_mut()
        && *last_color == color
    {
        *last_len += len;
        return;
    }
    spans.push((len, color));
}

fn classify_glsl_ident(word: &str) -> u32 {
    match word {
        "const" | "uniform" | "varying" | "attribute" | "in" | "out" | "inout" | "highp"
        | "mediump" | "lowp" | "precision" | "struct" | "if" | "else" | "for" | "while"
        | "do" | "switch" | "case" | "default" | "break" | "continue" | "return" | "discard"
        | "true" | "false" | "flat" | "smooth" | "layout" => SYN_KEYWORD,

        "void" | "bool" | "int" | "uint" | "float" | "double" | "vec2" | "vec3" | "vec4"
        | "ivec2" | "ivec3" | "ivec4" | "uvec2" | "uvec3" | "uvec4" | "bvec2" | "bvec3"
        | "bvec4" | "mat2" | "mat3" | "mat4" | "mat2x2" | "mat2x3" | "mat2x4" | "mat3x2"
        | "mat3x3" | "mat3x4" | "mat4x2" | "mat4x3" | "mat4x4" | "sampler2D"
        | "samplerCube" | "BoardView" => SYN_TYPE,

        "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "radians" | "degrees" | "pow"
        | "exp" | "log" | "exp2" | "log2" | "sqrt" | "inversesqrt" | "abs" | "sign"
        | "floor" | "ceil" | "fract" | "mod" | "min" | "max" | "clamp" | "mix" | "step"
        | "smoothstep" | "length" | "distance" | "dot" | "cross" | "normalize"
        | "faceforward" | "reflect" | "refract" | "lessThan" | "lessThanEqual"
        | "greaterThan" | "greaterThanEqual" | "equal" | "notEqual" | "any" | "all"
        | "not" | "texture" | "texture2D" | "dFdx" | "dFdy" | "fwidth"
        | "graphicsSample" | "decodeBoardView" | "decodeRenderWord" | "boardPoint"
        | "trackTexel" | "trackEase" | "TIME" | "BOARD_WORLD_SCALE"
        | "EXTRA_ACTOR_UNIFORM1" | "EXTRA_ACTOR_UNIFORM2" | "EXTRA_ACTOR_UNIFORM3"
        | "EXTRA_ACTOR_UNIFORM4" | "TEXTURE_0" | "TEXTURE_1" | "TEXTURE_2"
        | "PANEL_BACKGROUND" => SYN_BUILTIN,

        _ => theme::BRIGHT,
    }
}
