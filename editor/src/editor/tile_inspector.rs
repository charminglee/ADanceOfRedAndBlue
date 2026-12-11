mod angle;
mod related_events;

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use gpui::{
    App, Context, CursorStyle, Div, Entity, FontWeight, Hsla, MouseButton, MouseDownEvent,
    PathBuilder, Pixels, Point, RenderImage, ScrollHandle, SharedString, Stateful, Subscription,
    Window, canvas, deferred, div, point, prelude::*, px, rgb,
};
use image::{Frame, RgbaImage};
use serde_json::{Map, Value, json};

use self::related_events::{RelatedAction, collect_related_actions};
use super::{
    Drag, EditTransition, Editor, ViewportMode,
    text_field::{TextField, TextFieldEvent},
    view::{ButtonStyle, button, tooltip},
};
use crate::{
    builder::model::supports_terminal_event,
    convert::{SUPPORTED_EVENT_TYPES, SUPPORTED_FILTERS},
    mcp::schema::{
        CAMERA_RELATIVE_TO, FLASH_PLANES, SUPPORTED_EASES, TILE_REF_ANCHORS, TRACK_ANIMATIONS,
        TRACK_DISAPPEAR_ANIMATIONS, normalize_action,
    },
    resources,
    theme::{self, icon, path, tone, ui},
};

const CHECKPOINT_TEAL: u32 = 0x47d4b4;
const SPEED_TYPES: &[&str] = &["bpm", "multiplier"];
const TRACK_COLOR_TYPES: &[&str] = &["Single"];

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct ParamFieldKey {
    pub(super) action_index: usize,
    pub(super) field: &'static str,
    pub(super) slot: u8,
}

struct ParamFieldEntry {
    field: Entity<TextField>,
    _submit_sub: Subscription,
    _blur_sub: Subscription,
}

#[derive(Default)]
struct TileEventIcons {
    rabbit: Option<Arc<RenderImage>>,
    snail: Option<Arc<RenderImage>>,
    twirl_cw: Option<Arc<RenderImage>>,
    twirl_ccw: Option<Arc<RenderImage>>,
}

impl TileEventIcons {
    fn load() -> Self {
        let Ok(paths) = resources::resolve_runtime() else {
            return Self::default();
        };
        let atlas_path = paths.root.join("src/rp/textures/entity/adrb/graphics_atlas.png");
        let Ok(img) = image::open(&atlas_path) else {
            return Self::default();
        };
        let rgba = img.to_rgba8();
        let rabbit = crop_bgra(&rgba, 192, 0, 38, 38, None, false);
        let snail = crop_bgra(&rgba, 0, 0, 38, 38, None, false);
        let twirl_tint = Some([199u8, 153, 250]);
        let twirl_ccw = crop_bgra(&rgba, 256, 0, 128, 128, twirl_tint, false);
        let twirl_cw = crop_bgra(&rgba, 256, 0, 128, 128, twirl_tint, true);
        Self {
            rabbit,
            snail,
            twirl_cw,
            twirl_ccw,
        }
    }
}

fn crop_bgra(
    atlas: &RgbaImage,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    tint_rgb: Option<[u8; 3]>,
    flip_x: bool,
) -> Option<Arc<RenderImage>> {
    if x + w > atlas.width() || y + h > atlas.height() {
        return None;
    }
    let mut bytes = Vec::with_capacity((w * h * 4) as usize);
    for row in 0..h {
        for col in 0..w {
            let src_col = if flip_x { w - 1 - col } else { col };
            let px = atlas.get_pixel(x + src_col, y + row).0;
            let (r, g, b, a) = if let Some([tr, tg, tb]) = tint_rgb {
                let a = ((u16::from(px[3]) * 230) / 255) as u8;
                (tr, tg, tb, a)
            } else {
                (px[0], px[1], px[2], px[3])
            };
            // GPUI RenderImage 使用 BGRA 通道顺序。
            bytes.extend_from_slice(&[b, g, r, a]);
        }
    }
    let raw = RgbaImage::from_raw(w, h, bytes)?;
    Some(Arc::new(RenderImage::new([Frame::new(raw)])))
}

#[derive(Clone, Copy)]
enum EventIconKind {
    SpeedUp,
    SlowDown,
    TwirlCw,
    TwirlCcw,
    Checkpoint,
    Pause,
}

#[derive(Clone, Copy)]
enum ParamKind {
    Number {
        placeholder: &'static str,
        integer: bool,
    },
    Bool {
        default: bool,
    },
    Text {
        placeholder: &'static str,
    },
    Color {
        placeholder: &'static str,
    },
    Enum {
        options: &'static [&'static str],
        optional: bool,
    },
    Vec2 {
        x_placeholder: &'static str,
        y_placeholder: &'static str,
    },
    TileRef,
}

#[derive(Clone, Copy)]
struct ParamSpec {
    key: &'static str,
    label: &'static str,
    kind: ParamKind,
}

pub(super) struct TileInspectorState {
    icons: TileEventIcons,
    angle_field: Entity<TextField>,
    _angle_submit_sub: Subscription,
    _angle_blur_sub: Subscription,
    last_floor: Option<usize>,
    expanded: HashSet<usize>,
    event_scroll: ScrollHandle,
    add_menu_open: bool,
    open_enum: Option<(usize, &'static str)>,
    param_fields: HashMap<ParamFieldKey, ParamFieldEntry>,
}

impl TileInspectorState {
    pub fn new(window: &mut Window, cx: &mut Context<Editor>) -> Self {
        let angle_field = cx.new(|cx| {
            TextField::new("", "0", cx)
                .compact(true)
                .mono(true)
                .emit_events(true)
        });
        let angle_focus = angle_field.read(cx).focus_handle().clone();
        let angle_submit_sub =
            cx.subscribe(&angle_field, |editor, _, event: &TextFieldEvent, cx| {
                match event {
                    TextFieldEvent::Submit => editor.commit_tile_angle(cx),
                    TextFieldEvent::Cancel => editor.sync_tile_inspector(cx),
                }
            });
        let angle_blur_sub = cx.on_blur(&angle_focus, window, |editor, _, cx| {
            editor.commit_tile_angle(cx);
        });
        Self {
            icons: TileEventIcons::load(),
            angle_field,
            _angle_submit_sub: angle_submit_sub,
            _angle_blur_sub: angle_blur_sub,
            last_floor: None,
            expanded: HashSet::new(),
            event_scroll: ScrollHandle::new(),
            add_menu_open: false,
            open_enum: None,
            param_fields: HashMap::new(),
        }
    }

    pub fn is_input_focused(&self, window: &Window, cx: &App) -> bool {
        if self.angle_field.read(cx).focus_handle().is_focused(window) {
            return true;
        }
        self.param_fields
            .values()
            .any(|entry| entry.field.read(cx).focus_handle().is_focused(window))
    }

    pub fn has_open_popup(&self) -> bool {
        self.add_menu_open || self.open_enum.is_some()
    }

    pub fn close_popups(&mut self) -> bool {
        let had = self.has_open_popup();
        self.add_menu_open = false;
        self.open_enum = None;
        had
    }
}

impl Editor {
    pub(super) fn sync_tile_inspector(&mut self, cx: &mut Context<Self>) {
        let current_floor = self.chart.as_ref().map(|_| self.selected);
        if self.tile_inspector.last_floor != current_floor {
            self.tile_inspector.last_floor = current_floor;
            self.tile_inspector.expanded.clear();
            self.tile_inspector.event_scroll = ScrollHandle::new();
            self.tile_inspector.add_menu_open = false;
            self.tile_inspector.open_enum = None;
            self.tile_inspector.param_fields.clear();
        }
        let angle_text = self
            .chart
            .as_ref()
            .and_then(|chart| chart.angle_at(self.selected))
            .map(|value| value.to_string())
            .unwrap_or_default();
        self.tile_inspector
            .angle_field
            .update(cx, |field, cx| field.set_text(angle_text, cx));

        let actions = self
            .chart
            .as_ref()
            .and_then(|chart| chart.source.get("actions"))
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let selected = self.selected;
        let mut param_indices: HashSet<usize> = actions
            .iter()
            .enumerate()
            .filter_map(|(index, action)| {
                let action = action.as_object()?;
                let floor = action.get("floor").and_then(Value::as_u64)? as usize;
                (floor == selected && !event_param_specs(action_event_type(action)).is_empty())
                    .then_some(index)
            })
            .collect();
        if let Some(chart) = &self.chart {
            param_indices.extend(
                collect_related_actions(chart, selected)
                    .into_iter()
                    .filter(|item| !event_param_specs(item.event_type).is_empty())
                    .map(|item| item.index),
            );
        }
        self.tile_inspector
            .expanded
            .retain(|idx| param_indices.contains(idx));
        self.tile_inspector
            .param_fields
            .retain(|key, _| param_indices.contains(&key.action_index));
        if let Some((idx, _)) = self.tile_inspector.open_enum
            && !param_indices.contains(&idx)
        {
            self.tile_inspector.open_enum = None;
        }
        for (&key, entry) in &self.tile_inspector.param_fields {
            if let Some(action) = actions.get(key.action_index).and_then(Value::as_object) {
                let text = format_action_param_slot(action, key.field, key.slot);
                entry.field.update(cx, |field, cx| field.set_text(text, cx));
            }
        }
    }

    pub(super) fn is_tile_inspector_focused(&self, window: &Window, cx: &App) -> bool {
        self.tile_inspector.is_input_focused(window, cx)
    }

    pub(super) fn close_tile_inspector_popups(&mut self, cx: &mut Context<Self>) -> bool {
        if self.tile_inspector.close_popups() {
            cx.notify();
            true
        } else {
            false
        }
    }

    fn commit_tile_angle(&mut self, cx: &mut Context<Self>) {
        if self.job.is_some() || self.playtest {
            self.sync_tile_inspector(cx);
            return;
        }
        let Some(chart) = &self.chart else {
            return;
        };
        let raw = self.tile_inspector.angle_field.read(cx).text().trim().to_owned();
        let Some(angle) = angle::parse_tile_angle(&raw) else {
            self.sync_tile_inspector(cx);
            return;
        };
        let Some(source) = chart.set_angle(self.selected, angle) else {
            self.sync_tile_inspector(cx);
            return;
        };
        self.apply_chart(source, EditTransition::Edit { jump: None }, cx);
    }

    fn toggle_midspin_angle(&mut self, cx: &mut Context<Self>) {
        if self.job.is_some() || self.playtest {
            return;
        }
        let Some(chart) = &self.chart else {
            return;
        };
        let current = chart.angle_at(self.selected).unwrap_or(0.0);
        let next = if (current - 999.0).abs() < 1e-6 {
            0.0
        } else {
            999.0
        };
        if let Some(source) = chart.set_angle(self.selected, next) {
            self.apply_chart(source, EditTransition::Edit { jump: None }, cx);
        }
    }

    fn toggle_event_expanded(
        &mut self,
        action_index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.tile_inspector.open_enum = None;
        if self.tile_inspector.expanded.contains(&action_index) {
            self.tile_inspector.expanded.remove(&action_index);
        } else {
            self.tile_inspector.expanded.insert(action_index);
            self.ensure_action_param_fields(action_index, window, cx);
        }
        cx.notify();
    }

    fn ensure_action_param_fields(
        &mut self,
        action_index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(action) = self
            .chart
            .as_ref()
            .and_then(|chart| chart.source.get("actions"))
            .and_then(Value::as_array)
            .and_then(|actions| actions.get(action_index))
            .and_then(Value::as_object)
            .cloned()
        else {
            return;
        };
        let event_type = action_event_type(&action);
        for spec in event_param_specs(event_type) {
            match spec.kind {
                ParamKind::Number { placeholder, .. }
                | ParamKind::Text { placeholder }
                | ParamKind::Color { placeholder } => {
                    self.ensure_param_field(
                        action_index,
                        spec.key,
                        0,
                        &action,
                        placeholder,
                        !matches!(spec.kind, ParamKind::Text { .. }),
                        window,
                        cx,
                    );
                }
                ParamKind::Vec2 {
                    x_placeholder,
                    y_placeholder,
                } => {
                    self.ensure_param_field(
                        action_index,
                        spec.key,
                        0,
                        &action,
                        x_placeholder,
                        true,
                        window,
                        cx,
                    );
                    self.ensure_param_field(
                        action_index,
                        spec.key,
                        1,
                        &action,
                        y_placeholder,
                        true,
                        window,
                        cx,
                    );
                }
                ParamKind::TileRef => {
                    self.ensure_param_field(
                        action_index,
                        spec.key,
                        0,
                        &action,
                        "0",
                        true,
                        window,
                        cx,
                    );
                }
                ParamKind::Bool { .. } | ParamKind::Enum { .. } => {}
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn ensure_param_field(
        &mut self,
        action_index: usize,
        field_key: &'static str,
        slot: u8,
        action: &Map<String, Value>,
        placeholder: &'static str,
        mono: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = ParamFieldKey {
            action_index,
            field: field_key,
            slot,
        };
        if self.tile_inspector.param_fields.contains_key(&key) {
            return;
        }
        let initial = format_action_param_slot(action, field_key, slot);
        let field = cx.new(|cx| {
            TextField::new(initial, placeholder, cx)
                .compact(true)
                .mono(mono)
                .emit_events(true)
        });
        let focus = field.read(cx).focus_handle().clone();
        let submit_sub = cx.subscribe(&field, move |editor, _, event: &TextFieldEvent, cx| {
            match event {
                TextFieldEvent::Submit => editor.commit_action_param_field(key, cx),
                TextFieldEvent::Cancel => editor.sync_tile_inspector(cx),
            }
        });
        let blur_sub = cx.on_blur(&focus, window, move |editor, _, cx| {
            editor.commit_action_param_field(key, cx);
        });
        self.tile_inspector.param_fields.insert(
            key,
            ParamFieldEntry {
                field,
                _submit_sub: submit_sub,
                _blur_sub: blur_sub,
            },
        );
    }

    fn add_event_on_selected(
        &mut self,
        event_type: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.tile_inspector.add_menu_open = false;
        if self.job.is_some() || self.playtest {
            cx.notify();
            return;
        }
        let Some(chart) = &self.chart else {
            return;
        };
        let floor = self.selected;
        if floor == chart.steps.len() && !supports_terminal_event(event_type) {
            cx.notify();
            return;
        }
        let current_bpm = effective_bpm_at_floor(&chart.source, floor);
        let mut source = chart.source.clone();
        let actions = source
            .as_object_mut()
            .and_then(|obj| {
                obj.entry("actions")
                    .or_insert_with(|| Value::Array(Vec::new()))
                    .as_array_mut()
            })
            .expect("actions 必须为数组");
        let new_action = default_action(floor, event_type, current_bpm);
        let new_index = actions.len();
        actions.push(new_action);
        if !event_param_specs(event_type).is_empty() {
            self.tile_inspector.expanded.insert(new_index);
        }
        self.apply_chart(source, EditTransition::Edit { jump: None }, cx);
        // 展开后字段在下一帧渲染或回调时按需创建；立即聚焦不阻塞。
        let _ = window;
    }

    fn remove_event_at(&mut self, action_index: usize, cx: &mut Context<Self>) {
        self.tile_inspector.open_enum = None;
        if self.job.is_some() || self.playtest {
            return;
        }
        let Some(chart) = &self.chart else {
            return;
        };
        let mut source = chart.source.clone();
        let Some(actions) = source.get_mut("actions").and_then(Value::as_array_mut) else {
            return;
        };
        if action_index >= actions.len() {
            return;
        }
        actions.remove(action_index);
        // 清理并重映射展开集合与字段缓存，避免索引错位。
        self.tile_inspector.expanded = self
            .tile_inspector
            .expanded
            .iter()
            .filter_map(|&idx| {
                if idx == action_index {
                    None
                } else if idx > action_index {
                    Some(idx - 1)
                } else {
                    Some(idx)
                }
            })
            .collect();
        self.tile_inspector.param_fields.clear();
        self.apply_chart(source, EditTransition::Edit { jump: None }, cx);
    }

    fn update_action_field(
        &mut self,
        action_index: usize,
        mutate: impl FnOnce(&mut Map<String, Value>),
        cx: &mut Context<Self>,
    ) {
        if self.job.is_some() || self.playtest {
            self.sync_tile_inspector(cx);
            return;
        }
        let Some(chart) = &self.chart else {
            return;
        };
        let tile_count = chart.steps.len();
        let mut source = chart.source.clone();
        let Some(action) = source
            .get_mut("actions")
            .and_then(Value::as_array_mut)
            .and_then(|actions| actions.get_mut(action_index))
            .and_then(Value::as_object_mut)
        else {
            return;
        };
        let before = action.clone();
        mutate(action);
        if *action == before {
            return;
        }
        let candidate = Value::Object(action.clone());
        match normalize_action(&candidate, tile_count) {
            Ok(normalized) => {
                if let Some(slot) = source
                    .get_mut("actions")
                    .and_then(Value::as_array_mut)
                    .and_then(|actions| actions.get_mut(action_index))
                {
                    *slot = Value::Object(normalized);
                }
                self.apply_chart(source, EditTransition::Edit { jump: None }, cx);
            }
            Err(error) => {
                self.set_error(error);
                self.sync_tile_inspector(cx);
                cx.notify();
            }
        }
    }

    pub(super) fn begin_param_scrub(
        &mut self,
        key: ParamFieldKey,
        integer: bool,
        origin: Point<Pixels>,
        from_label: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.job.is_some() || self.playtest {
            return;
        }
        let Some(entry) = self.tile_inspector.param_fields.get(&key) else {
            return;
        };
        let field_ref = entry.field.read(cx);
        if !from_label && field_ref.focus_handle().is_focused(window) {
            return;
        }
        let raw = field_ref.text().trim();
        let initial = if raw.is_empty() {
            0.0
        } else if let Ok(v) = raw.parse::<f64>()
            && v.is_finite()
        {
            v
        } else {
            return;
        };
        let (step, px_per_step) = param_scrub_step(key.field, integer);
        self.drag = Some(Drag::ParamScrub {
            key,
            origin,
            initial,
            step,
            px_per_step,
            integer,
            moved: false,
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn update_param_scrub(
        &mut self,
        key: ParamFieldKey,
        initial: f64,
        step: f64,
        px_per_step: f32,
        integer: bool,
        delta_x: f32,
        shift: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(entry) = self.tile_inspector.param_fields.get(&key) else {
            return;
        };
        if entry.field.read(cx).focus_handle().is_focused(window) {
            window.focus(&self.board_focus);
        }
        let effective_step = if shift && !integer {
            step * 0.1
        } else {
            step
        };
        let raw_steps = (delta_x / px_per_step) as f64;
        let next = if integer {
            (initial + raw_steps.round() * effective_step).round()
        } else {
            let quantized = (initial + raw_steps * effective_step) / effective_step;
            quantized.round() * effective_step
        };
        let formatted = format_scrub_value(next, integer);
        entry.field.update(cx, |field, cx| {
            field.set_text(formatted, cx);
        });
    }

    pub(super) fn finish_param_scrub(&mut self, key: ParamFieldKey, cx: &mut Context<Self>) {
        self.commit_action_param_field(key, cx);
    }

    fn commit_action_param_field(&mut self, key: ParamFieldKey, cx: &mut Context<Self>) {
        let Some(raw) = self
            .tile_inspector
            .param_fields
            .get(&key)
            .map(|entry| entry.field.read(cx).text().trim().to_owned())
        else {
            return;
        };
        let Some(action) = self
            .chart
            .as_ref()
            .and_then(|chart| chart.source.get("actions"))
            .and_then(Value::as_array)
            .and_then(|actions| actions.get(key.action_index))
            .and_then(Value::as_object)
            .cloned()
        else {
            return;
        };
        let event_type = action_event_type(&action);
        let Some(spec) = event_param_specs(event_type)
            .iter()
            .find(|spec| spec.key == key.field)
        else {
            return;
        };

        match spec.kind {
            ParamKind::Number { integer, .. } => {
                if raw.is_empty() {
                    if is_required_field(event_type, spec.key) {
                        self.sync_tile_inspector(cx);
                        return;
                    }
                    self.update_action_field(
                        key.action_index,
                        |map| {
                            map.remove(spec.key);
                        },
                        cx,
                    );
                } else if integer {
                    let Ok(val) = raw.parse::<i64>() else {
                        self.sync_tile_inspector(cx);
                        return;
                    };
                    self.update_action_field(
                        key.action_index,
                        |map| {
                            map.insert(spec.key.into(), json!(val));
                        },
                        cx,
                    );
                } else {
                    let Ok(val) = raw.parse::<f64>() else {
                        self.sync_tile_inspector(cx);
                        return;
                    };
                    if !val.is_finite() {
                        self.sync_tile_inspector(cx);
                        return;
                    }
                    let number = clean_json_number(val);
                    self.update_action_field(
                        key.action_index,
                        |map| {
                            map.insert(spec.key.into(), number);
                        },
                        cx,
                    );
                }
            }
            ParamKind::Text { .. } => {
                self.update_action_field(
                    key.action_index,
                    |map| {
                        if raw.is_empty() {
                            map.remove(spec.key);
                        } else {
                            map.insert(spec.key.into(), Value::String(raw));
                        }
                    },
                    cx,
                );
            }
            ParamKind::Color { .. } => {
                let cleaned = raw.trim_start_matches('#').to_owned();
                self.update_action_field(
                    key.action_index,
                    |map| {
                        if cleaned.is_empty() {
                            map.remove(spec.key);
                        } else {
                            map.insert(spec.key.into(), Value::String(cleaned));
                        }
                    },
                    cx,
                );
            }
            ParamKind::Vec2 { .. } => {
                let other_key = ParamFieldKey {
                    action_index: key.action_index,
                    field: key.field,
                    slot: if key.slot == 0 { 1 } else { 0 },
                };
                let other_raw = self
                    .tile_inspector
                    .param_fields
                    .get(&other_key)
                    .map(|entry| entry.field.read(cx).text().trim().to_owned())
                    .unwrap_or_default();
                let (rx, ry) = if key.slot == 0 {
                    (raw, other_raw)
                } else {
                    (other_raw, raw)
                };
                if rx.is_empty() && ry.is_empty() {
                    self.update_action_field(
                        key.action_index,
                        |map| {
                            map.remove(spec.key);
                        },
                        cx,
                    );
                    return;
                }
                let vx = if rx.is_empty() {
                    Some(0.0)
                } else {
                    rx.parse::<f64>().ok().filter(|v| v.is_finite())
                };
                let vy = if ry.is_empty() {
                    if spec.key == "scale" { vx } else { Some(0.0) }
                } else {
                    ry.parse::<f64>().ok().filter(|v| v.is_finite())
                };
                let (Some(vx), Some(vy)) = (vx, vy) else {
                    self.sync_tile_inspector(cx);
                    return;
                };
                self.update_action_field(
                    key.action_index,
                    |map| {
                        map.insert(
                            spec.key.into(),
                            Value::Array(vec![clean_json_number(vx), clean_json_number(vy)]),
                        );
                    },
                    cx,
                );
            }
            ParamKind::TileRef => {
                if raw.is_empty() {
                    self.update_action_field(
                        key.action_index,
                        |map| {
                            map.remove(spec.key);
                        },
                        cx,
                    );
                    return;
                }
                let Ok(offset) = raw.parse::<i64>() else {
                    self.sync_tile_inspector(cx);
                    return;
                };
                let anchor = current_tile_ref_anchor(&action, spec.key).to_owned();
                self.update_action_field(
                    key.action_index,
                    |map| {
                        map.insert(spec.key.into(), json!([offset, anchor]));
                    },
                    cx,
                );
            }
            ParamKind::Bool { .. } | ParamKind::Enum { .. } => {}
        }
    }

    fn set_action_bool(
        &mut self,
        action_index: usize,
        field_key: &'static str,
        next: bool,
        cx: &mut Context<Self>,
    ) {
        self.update_action_field(
            action_index,
            |map| {
                map.insert(field_key.into(), Value::Bool(next));
            },
            cx,
        );
    }

    fn set_action_enum(
        &mut self,
        action_index: usize,
        field_key: &'static str,
        value: Option<&'static str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.tile_inspector.open_enum = None;
        let current_bpm = self
            .chart
            .as_ref()
            .map(|chart| effective_bpm_at_floor(&chart.source, self.selected))
            .unwrap_or(120.0);
        self.update_action_field(
            action_index,
            |map| {
                if field_key == "speed_type" {
                    let next = value.unwrap_or("bpm");
                    map.insert("speed_type".into(), Value::String(next.to_owned()));
                    if next == "multiplier" {
                        map.remove("beats_per_minute");
                        map.entry("bpm_multiplier").or_insert_with(|| json!(1.0));
                    } else {
                        map.remove("bpm_multiplier");
                        map.entry("beats_per_minute")
                            .or_insert_with(|| clean_json_number(current_bpm));
                    }
                    return;
                }
                match value {
                    Some(v) => {
                        map.insert(field_key.into(), Value::String(v.to_owned()));
                    }
                    None => {
                        map.remove(field_key);
                    }
                }
            },
            cx,
        );
        self.ensure_action_param_fields(action_index, window, cx);
        cx.notify();
    }

    fn set_action_tile_ref_anchor(
        &mut self,
        action_index: usize,
        field_key: &'static str,
        anchor: &'static str,
        cx: &mut Context<Self>,
    ) {
        self.tile_inspector.open_enum = None;
        self.update_action_field(
            action_index,
            |map| {
                let offset = map
                    .get(field_key)
                    .and_then(Value::as_array)
                    .and_then(|arr| arr.first())
                    .and_then(Value::as_i64)
                    .unwrap_or(0);
                map.insert(field_key.into(), json!([offset, anchor]));
            },
            cx,
        );
    }

    pub(super) fn tile_inspector_card(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let can_edit = self.chart.is_some() && !self.playtest && self.job.is_none() && !self.is_reloading();

        // 确保当前展开事件的参数输入框均已就绪。
        let expanded_indices: Vec<usize> = self.tile_inspector.expanded.iter().copied().collect();
        for idx in expanded_indices {
            self.ensure_action_param_fields(idx, window, cx);
        }

        let mut card = div()
            .flex()
            .flex_col()
            .gap(ui(7.0))
            .px(ui(11.0))
            .py(ui(8.0))
            .rounded(px(theme::RADIUS))
            .border_1()
            .border_color(rgb(theme::BORDER))
            .bg(rgb(theme::CARD));

        let Some(chart) = &self.chart else {
            return card
                .child(static_meta("砖号", "—", true))
                .child(static_meta("角度", "—", true))
                .child(static_meta("采音", "—", false))
                .child(static_meta("乐器", "—", false));
        };

        let floor = self.selected;
        let terminal = floor == chart.steps.len();
        let (note, instrument) = chart.details(floor);
        let note = note.to_owned();
        let instrument = instrument.to_owned();
        let is_midspin = chart
            .angle_at(floor)
            .is_some_and(|angle| (angle - 999.0).abs() < 1e-6);

        let floor_actions = collect_floor_actions(&chart.source, floor);
        let related = collect_related_actions(chart, floor);

        // 基础信息：砖号、角度（可编辑 + 中旋切换）、采音、乐器
        card = card
            .child(static_meta("砖号", floor.to_string(), true))
            .when(terminal, |card| card.child(static_meta("角度", "—", true)))
            .when(!terminal, |card| {
                card.child(self.angle_editor_row(is_midspin, can_edit, cx))
            })
            .child(static_meta("采音", note, false))
            .child(static_meta("乐器", instrument, false));

        // 事件列表区域（可增删、可折叠编辑参数、自带图标事件显示图标）
        card = card.child(self.events_section(&floor_actions, &related, can_edit, terminal, cx));

        // 底部添加地砖按钮
        card = card.child(
            div()
                .mt(ui(2.0))
                .pt(ui(7.0))
                .border_t_1()
                .border_color(rgb(theme::BORDER))
                .flex()
                .justify_end()
                .child(
                    button(
                        "append-tile",
                        Some("添加地砖"),
                        None,
                        ButtonStyle::Outline,
                        can_edit,
                        cx.listener(|editor, _, _, cx| editor.append_tile(cx)),
                    )
                    .h(ui(24.0))
                    .px(ui(8.0)),
                ),
        );

        card
    }

    fn angle_editor_row(&self, is_midspin: bool, enabled: bool, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .items_center()
            .gap(ui(8.0))
            .child(
                div()
                    .w(ui(44.0))
                    .flex_shrink_0()
                    .text_size(ui(12.0))
                    .text_color(rgb(theme::MUTED))
                    .child("角度"),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(ui(4.0))
                    .when(!enabled, |row| row.opacity(0.5))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(self.tile_inspector.angle_field.clone()),
                    )
                    .child(
                        div()
                            .id("toggle-midspin")
                            .flex()
                            .flex_shrink_0()
                            .h(ui(22.0))
                            .px(ui(6.0))
                            .items_center()
                            .justify_center()
                            .rounded(ui(4.0))
                            .border_1()
                            .border_color(if is_midspin {
                                tone(theme::BLUE, 0.7)
                            } else {
                                rgb(theme::DIVIDER).into()
                            })
                            .bg(if is_midspin {
                                tone(theme::BLUE, 0.28)
                            } else {
                                tone(theme::WHITE, 0.0)
                            })
                            .text_size(ui(10.5))
                            .text_color(rgb(if is_midspin {
                                theme::BRIGHT
                            } else {
                                theme::MUTED
                            }))
                            .when(enabled, |btn| {
                                btn.cursor_pointer()
                                    .hover(move |s| {
                                        s.bg(if is_midspin {
                                            tone(theme::BLUE, 0.42)
                                        } else {
                                            rgb(theme::HOVER).into()
                                        })
                                        .text_color(rgb(theme::WHITE))
                                    })
                                    .active(|s| s.bg(rgb(theme::PRESSED)))
                                    .on_click(cx.listener(|editor, _, _, cx| {
                                        editor.toggle_midspin_angle(cx)
                                    }))
                            })
                            .child("中旋"),
                    ),
            )
    }

    fn events_section(
        &self,
        floor_actions: &[EventCardItem<'_>],
        related: &[RelatedAction<'_>],
        can_edit: bool,
        terminal: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let count = floor_actions.len() + related.len();
        let add_open = self.tile_inspector.add_menu_open;

        let mut add_trigger = div().relative().child(
            div()
                .id("tile-add-event")
                .flex()
                .h(ui(20.0))
                .px(ui(6.0))
                .items_center()
                .gap(ui(3.0))
                .rounded(ui(4.0))
                .border_1()
                .border_color(rgb(if add_open {
                    theme::BLUE_TRACK
                } else {
                    theme::DIVIDER
                }))
                .bg(if add_open {
                    tone(theme::BLUE, 0.22)
                } else {
                    tone(theme::WHITE, 0.0)
                })
                .text_size(ui(11.0))
                .text_color(rgb(if add_open { theme::BRIGHT } else { theme::TEXT }))
                .when(can_edit, |btn| {
                    btn.cursor_pointer()
                        .hover(|s| s.bg(rgb(theme::HOVER)).text_color(rgb(theme::WHITE)))
                        .active(|s| s.bg(rgb(theme::PRESSED)))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(|editor, _, _, cx| {
                            editor.tile_inspector.open_enum = None;
                            editor.tile_inspector.add_menu_open =
                                !editor.tile_inspector.add_menu_open;
                            cx.notify();
                        }))
                })
                .when(!can_edit, |btn| btn.opacity(0.42))
                .child(icon("plus", 10.5, theme::TEXT))
                .child("添加"),
        );

        if add_open && can_edit {
            add_trigger = add_trigger.child(self.add_event_dropdown(terminal, cx));
        }

        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(ui(6.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(ui(6.0))
                    .child(
                        div()
                            .text_size(ui(11.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(theme::MUTED))
                            .child("事件"),
                    )
                    .when(count > 0, |row| {
                        row.child(
                            div()
                                .px(ui(5.0))
                                .py(ui(0.5))
                                .rounded(ui(3.0))
                                .bg(tone(theme::BLUE, 0.18))
                                .font_family(theme::MONO)
                                .text_size(ui(10.0))
                                .text_color(rgb(theme::BLUE_TEXT))
                                .child(count.to_string()),
                        )
                    }),
            )
            .child(add_trigger);

        let mut section = div()
            .mt(ui(2.0))
            .pt(ui(7.0))
            .border_t_1()
            .border_color(rgb(theme::BORDER))
            .flex()
            .flex_col()
            .gap(ui(6.0))
            .child(header);

        if count > 0 {
            let mut list = div()
                .id("tile-events-list")
                .flex()
                .flex_col()
                .gap(ui(4.0))
                .max_h(ui(300.0))
                .overflow_y_scroll()
                .track_scroll(&self.tile_inspector.event_scroll);
            for item in floor_actions {
                list = list.child(self.event_fold_card(item, None, can_edit, cx));
            }
            if !related.is_empty() {
                list = list.child(
                    div()
                        .mt(ui(3.0))
                        .text_size(ui(11.5))
                        .text_color(rgb(theme::MUTED))
                        .child("关联事件"),
                );
                for item in related {
                    list = list.child(self.event_fold_card(
                        &EventCardItem {
                            action_index: item.index,
                            event_type: item.event_type,
                            icon: default_event_icon(item.event_type),
                            action: item.action,
                        },
                        Some(item.floor),
                        can_edit,
                        cx,
                    ));
                }
            }
            section = section.child(list);
        }

        section
    }

    fn jump_to_event(
        &mut self,
        floor: usize,
        action_index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.job.is_some() || self.playtest || self.is_reloading() {
            return;
        }
        let Some(chart) = &self.chart else {
            return;
        };
        let actions = collect_floor_actions(&chart.source, floor);
        let Some((row, action)) = actions
            .iter()
            .enumerate()
            .find(|(_, action)| action.action_index == action_index)
        else {
            return;
        };
        let expandable = !event_param_specs(action.event_type).is_empty();
        self.set_viewport_mode(ViewportMode::Chart, window, cx);
        self.select_floor(floor, cx);
        window.focus(&self.board_focus);
        if expandable {
            self.tile_inspector.expanded.insert(action_index);
        }
        self.tile_inspector.event_scroll.scroll_to_top_of_item(row);
        cx.notify();
    }

    fn add_event_dropdown(&self, terminal: bool, cx: &mut Context<Self>) -> gpui::Deferred {
        let mut items = div()
            .id("add-event-menu-list")
            .flex()
            .flex_col()
            .max_h(ui(260.0))
            .overflow_y_scroll()
            .p(ui(4.0))
            .gap(ui(1.0));

        for (idx, &event_type) in SUPPORTED_EVENT_TYPES.iter().enumerate() {
            let icon_kind = default_event_icon(event_type);
            let enabled = !terminal || supports_terminal_event(event_type);
            items = items.child(
                div()
                    .id(("add-event-opt", idx))
                    .flex()
                    .items_center()
                    .gap(ui(6.0))
                    .h(ui(24.0))
                    .px(ui(7.0))
                    .rounded(ui(4.0))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .when(enabled, |row| {
                        row.cursor_pointer()
                            .hover(|s| s.bg(rgb(theme::HOVER)))
                            .active(|s| s.bg(rgb(theme::PRESSED)))
                            .on_click(cx.listener(move |editor, _, window, cx| {
                                editor.add_event_on_selected(event_type, window, cx);
                            }))
                    })
                    .when(!enabled, |row| row.opacity(0.42))
                    .child(self.event_icon_slot(icon_kind))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(ui(11.5))
                            .text_color(rgb(theme::BRIGHT))
                            .child(event_type),
                    ),
            );
        }

        deferred(
            div()
                .id("add-event-dropdown")
                .absolute()
                .top(ui(24.0))
                .right_0()
                .w(ui(148.0))
                .rounded(px(theme::RADIUS))
                .border_1()
                .border_color(rgb(theme::DIVIDER))
                .bg(rgb(theme::CARD))
                .shadow_lg()
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                .on_scroll_wheel(|_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .child(items),
        )
        .with_priority(3)
    }

    fn event_fold_card(
        &self,
        item: &EventCardItem<'_>,
        source_floor: Option<usize>,
        can_edit: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let action_index = item.action_index;
        let expandable = !event_param_specs(item.event_type).is_empty();
        let expanded = expandable && self.tile_inspector.expanded.contains(&action_index);
        let group_name: SharedString = format!("tile-event-item-{action_index}").into();
        let summary = event_summary(item.event_type, item.action);
        let has_summary = !summary.is_empty();

        let header = div()
            .id(("tile-event-header", action_index))
            .group(group_name.clone())
            .flex()
            .items_center()
            .gap(ui(5.0))
            .h(ui(26.0))
            .px(ui(6.0))
            .when(expandable, |row| {
                row.cursor_pointer()
                    .hover(|s| s.bg(rgb(theme::HOVER)))
                    .on_click(cx.listener(move |editor, _, window, cx| {
                        editor.toggle_event_expanded(action_index, window, cx);
                    }))
                    .child(icon(
                        if expanded {
                            "chevron-down"
                        } else {
                            "chevron-right"
                        },
                        10.5,
                        theme::MUTED,
                    ))
            })
            .when_some(source_floor, |row, floor| {
                row.child(
                    div()
                        .flex_shrink_0()
                        .px(ui(5.0))
                        .rounded(ui(4.0))
                        .bg(tone(theme::BLUE, 0.22))
                        .font_family(theme::MONO)
                        .text_size(ui(10.5))
                        .text_color(rgb(theme::BLUE_TEXT))
                        .child(floor.to_string()),
                )
            })
            .when_some(item.icon, |row, kind| row.child(self.event_icon_view(kind)))
            .child(
                div()
                    .truncate()
                    .text_size(ui(11.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(theme::BRIGHT))
                    .child(item.event_type.to_owned()),
            )
            .when(!expanded && has_summary, |row| {
                row.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_right()
                        .font_family(theme::MONO)
                        .text_size(ui(10.5))
                        .text_color(rgb(theme::MUTED))
                        .child(summary),
                )
            })
            .when(expanded || !has_summary, |row| {
                row.child(div().flex_1())
            })
            .when_some(source_floor.filter(|_| can_edit), |row, floor| {
                row.child(
                    div()
                        .id(("tile-event-jump", action_index))
                        .flex()
                        .flex_shrink_0()
                        .size(ui(18.0))
                        .items_center()
                        .justify_center()
                        .rounded(ui(3.0))
                        .cursor_pointer()
                        .invisible()
                        .group_hover(group_name.clone(), |s| s.visible())
                        .hover(|s| s.bg(tone(theme::BLUE, 0.22)))
                        .active(|s| s.bg(tone(theme::BLUE, 0.36)))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |editor, _, window, cx| {
                            editor.jump_to_event(floor, action_index, window, cx);
                            cx.stop_propagation();
                        }))
                        .tooltip(tooltip("跳转到事件所在砖", None))
                        .child(icon("arrow-right", 11.0, theme::BLUE_TEXT)),
                )
            })
            .when(can_edit && source_floor.is_none(), |row| {
                row.child(
                    div()
                        .id(("tile-event-delete", action_index))
                        .flex()
                        .flex_shrink_0()
                        .size(ui(18.0))
                        .items_center()
                        .justify_center()
                        .rounded(ui(3.0))
                        .cursor_pointer()
                        .invisible()
                        .group_hover(group_name, |s| s.visible())
                        .hover(|s| s.bg(tone(theme::ERROR, 0.22)))
                        .active(|s| s.bg(tone(theme::ERROR, 0.36)))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |editor, _, _, cx| {
                            editor.remove_event_at(action_index, cx);
                            cx.stop_propagation();
                        }))
                        .child(icon("close", 9.0, theme::TEXT)),
                )
            });

        let mut card = div()
            .flex()
            .flex_col()
            .rounded(ui(4.0))
            .border_1()
            .border_color(rgb(if expanded {
                theme::DIVIDER
            } else {
                theme::BORDER
            }))
            .bg(rgb(theme::WINDOW))
            .child(header);

        if expanded {
            let specs = visible_param_specs(item.event_type, item.action);
            let mut body = div()
                .flex()
                .flex_col()
                .gap(ui(5.0))
                .px(ui(7.0))
                .py(ui(6.0))
                .border_t_1()
                .border_color(rgb(theme::BORDER));
            for spec in specs {
                body = body.child(self.param_row(action_index, item.action, spec, can_edit, cx));
            }
            card = card.child(body);
        }

        card
    }

    fn param_row(
        &self,
        action_index: usize,
        action: &Map<String, Value>,
        spec: ParamSpec,
        can_edit: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut label_scrub: Option<(ParamFieldKey, bool)> = None;
        let control: Div = match spec.kind {
            ParamKind::Number { integer, .. } => {
                let key = ParamFieldKey {
                    action_index,
                    field: spec.key,
                    slot: 0,
                };
                if can_edit {
                    label_scrub = Some((key, integer));
                }
                if let Some(entry) = self.tile_inspector.param_fields.get(&key) {
                    let mut box_div = div().flex_1().min_w_0().child(entry.field.clone());
                    if can_edit {
                        box_div = box_div.capture_any_mouse_down(cx.listener(
                            move |editor, event: &MouseDownEvent, window, cx| {
                                if event.button == MouseButton::Left {
                                    editor.begin_param_scrub(
                                        key,
                                        integer,
                                        event.position,
                                        false,
                                        window,
                                        cx,
                                    );
                                }
                            },
                        ));
                    }
                    box_div
                } else {
                    div().flex_1()
                }
            }
            ParamKind::Text { .. } => {
                let key = ParamFieldKey {
                    action_index,
                    field: spec.key,
                    slot: 0,
                };
                if let Some(entry) = self.tile_inspector.param_fields.get(&key) {
                    div().flex_1().min_w_0().child(entry.field.clone())
                } else {
                    div().flex_1()
                }
            }
            ParamKind::Color { .. } => {
                let key = ParamFieldKey {
                    action_index,
                    field: spec.key,
                    slot: 0,
                };
                let swatch = action
                    .get(spec.key)
                    .and_then(Value::as_str)
                    .and_then(parse_hex_rgb);
                let mut row = div().flex().flex_1().min_w_0().items_center().gap(ui(4.0));
                if let Some(color) = swatch {
                    row = row.child(
                        div()
                            .size(ui(14.0))
                            .flex_shrink_0()
                            .rounded(ui(3.0))
                            .border_1()
                            .border_color(rgb(theme::DIVIDER))
                            .bg(rgb(color)),
                    );
                }
                if let Some(entry) = self.tile_inspector.param_fields.get(&key) {
                    row = row.child(div().flex_1().min_w_0().child(entry.field.clone()));
                }
                row
            }
            ParamKind::Bool { default } => {
                let checked = action
                    .get(spec.key)
                    .and_then(Value::as_bool)
                    .unwrap_or(default);
                let field_key = spec.key;
                div().flex().flex_1().items_center().child(
                    div()
                        .id(SharedString::from(format!("param-bool-{action_index}-{field_key}")))
                        .flex()
                        .items_center()
                        .gap(ui(5.0))
                        .h(ui(22.0))
                        .px(ui(7.0))
                        .rounded(ui(4.0))
                        .border_1()
                        .border_color(if checked {
                            tone(theme::BLUE, 0.72)
                        } else {
                            rgb(theme::DIVIDER).into()
                        })
                        .bg(if checked {
                            tone(theme::BLUE, 0.25)
                        } else {
                            rgb(theme::CANVAS).into()
                        })
                        .text_size(ui(11.0))
                        .text_color(rgb(if checked {
                            theme::BRIGHT
                        } else {
                            theme::MUTED
                        }))
                        .when(can_edit, |btn| {
                            btn.cursor_pointer()
                                .hover(|s| s.bg(rgb(theme::HOVER)))
                                .on_click(cx.listener(move |editor, _, _, cx| {
                                    editor.set_action_bool(action_index, field_key, !checked, cx);
                                }))
                        })
                        .child(if checked { "开启" } else { "关闭" }),
                )
            }
            ParamKind::Enum { options, optional } => {
                self.enum_select_control(action_index, spec.key, action, options, optional, can_edit, cx)
            }
            ParamKind::Vec2 { .. } => {
                let kx = ParamFieldKey {
                    action_index,
                    field: spec.key,
                    slot: 0,
                };
                let ky = ParamFieldKey {
                    action_index,
                    field: spec.key,
                    slot: 1,
                };
                let mut row = div().flex().flex_1().min_w_0().items_center().gap(ui(4.0));
                for key in [kx, ky] {
                    if let Some(entry) = self.tile_inspector.param_fields.get(&key) {
                        let mut cell = div().flex_1().min_w_0().child(entry.field.clone());
                        if can_edit {
                            cell = cell.capture_any_mouse_down(cx.listener(
                                move |editor, event: &MouseDownEvent, window, cx| {
                                    if event.button == MouseButton::Left {
                                        editor.begin_param_scrub(
                                            key,
                                            false,
                                            event.position,
                                            false,
                                            window,
                                            cx,
                                        );
                                    }
                                },
                            ));
                        }
                        row = row.child(cell);
                    }
                }
                row
            }
            ParamKind::TileRef => {
                let key = ParamFieldKey {
                    action_index,
                    field: spec.key,
                    slot: 0,
                };
                if can_edit {
                    label_scrub = Some((key, true));
                }
                let anchor = current_tile_ref_anchor(action, spec.key);
                let field_key = spec.key;
                let mut row = div().flex().flex_1().min_w_0().items_center().gap(ui(4.0));
                if let Some(entry) = self.tile_inspector.param_fields.get(&key) {
                    let mut cell = div().w(ui(46.0)).flex_shrink_0().child(entry.field.clone());
                    if can_edit {
                        cell = cell.capture_any_mouse_down(cx.listener(
                            move |editor, event: &MouseDownEvent, window, cx| {
                                if event.button == MouseButton::Left {
                                    editor.begin_param_scrub(
                                        key,
                                        true,
                                        event.position,
                                        false,
                                        window,
                                        cx,
                                    );
                                }
                            },
                        ));
                    }
                    row = row.child(cell);
                }
                row = row.child(self.tile_ref_anchor_control(
                    action_index,
                    field_key,
                    anchor,
                    can_edit,
                    cx,
                ));
                row
            }
        };

        let mut label_div = div()
            .w(ui(64.0))
            .flex_shrink_0()
            .truncate()
            .text_size(ui(11.0))
            .text_color(rgb(theme::MUTED))
            .child(spec.label);
        if let Some((key, integer)) = label_scrub {
            label_div = label_div
                .cursor(CursorStyle::ResizeLeftRight)
                .hover(|s| s.text_color(rgb(theme::TEXT)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |editor, event: &MouseDownEvent, window, cx| {
                        editor.begin_param_scrub(key, integer, event.position, true, window, cx);
                        cx.stop_propagation();
                    }),
                );
        }

        div()
            .flex()
            .items_center()
            .gap(ui(6.0))
            .when(!can_edit, |row| row.opacity(0.55))
            .child(label_div)
            .child(control)
    }

    #[allow(clippy::too_many_arguments)]
    fn enum_select_control(
        &self,
        action_index: usize,
        field_key: &'static str,
        action: &Map<String, Value>,
        options: &'static [&'static str],
        optional: bool,
        can_edit: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let current = action.get(field_key).and_then(Value::as_str);
        let is_open = self.tile_inspector.open_enum == Some((action_index, field_key));
        let is_ease = field_key == "ease";
        let display = current.unwrap_or("默认").to_owned();
        let trigger_id: SharedString = format!("enum-{action_index}-{field_key}").into();

        let mut value_row = div().flex().items_center().gap(ui(5.0)).flex_1().min_w_0();
        if is_ease && let Some(ease) = current {
            value_row = value_row.child(ease_curve_icon(
                ease.to_owned(),
                rgb(theme::BLUE_TEXT).into(),
            ));
        }
        value_row = value_row.child(
            div()
                .truncate()
                .font_family(theme::MONO)
                .text_size(ui(11.0))
                .text_color(rgb(if current.is_some() {
                    theme::BLUE_TEXT
                } else {
                    theme::MUTED
                }))
                .child(display),
        );

        let mut wrap = div().relative().flex_1().min_w_0().child(
            div()
                .id(trigger_id)
                .flex()
                .items_center()
                .justify_between()
                .gap(ui(4.0))
                .h(ui(22.0))
                .w_full()
                .px(ui(6.0))
                .rounded(ui(4.0))
                .border_1()
                .border_color(rgb(if is_open {
                    theme::BLUE_TRACK
                } else {
                    theme::DIVIDER
                }))
                .bg(rgb(theme::CANVAS))
                .when(can_edit, |btn| {
                    btn.cursor_pointer()
                        .hover(|s| s.bg(rgb(theme::HOVER)))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |editor, _, _, cx| {
                            editor.tile_inspector.add_menu_open = false;
                            if editor.tile_inspector.open_enum == Some((action_index, field_key)) {
                                editor.tile_inspector.open_enum = None;
                            } else {
                                editor.tile_inspector.open_enum = Some((action_index, field_key));
                            }
                            cx.notify();
                        }))
                })
                .child(value_row)
                .child(icon("chevron-down", 10.0, theme::MUTED)),
        );

        if is_open && can_edit {
            let mut list = div()
                .id(SharedString::from(format!("enum-list-{action_index}-{field_key}")))
                .flex()
                .flex_col()
                .max_h(ui(180.0))
                .overflow_y_scroll()
                .p(ui(3.0))
                .gap(ui(1.0));
            if optional {
                let selected = current.is_none();
                list = list.child(enum_option_row(
                    SharedString::from(format!("enum-opt-{action_index}-{field_key}-none")),
                    "默认（清除）",
                    selected,
                    None,
                    cx.listener(move |editor, _, window, cx| {
                        editor.set_action_enum(action_index, field_key, None, window, cx);
                    }),
                ));
            }
            for &opt in options {
                let selected = current == Some(opt);
                list = list.child(enum_option_row(
                    SharedString::from(format!("enum-opt-{action_index}-{field_key}-{opt}")),
                    opt,
                    selected,
                    is_ease.then_some(opt),
                    cx.listener(move |editor, _, window, cx| {
                        editor.set_action_enum(action_index, field_key, Some(opt), window, cx);
                    }),
                ));
            }
            wrap = wrap.child(
                deferred(
                    div()
                        .id(SharedString::from(format!("enum-pop-{action_index}-{field_key}")))
                        .absolute()
                        .top(ui(24.0))
                        .left_0()
                        .right_0()
                        .rounded(px(theme::RADIUS))
                        .border_1()
                        .border_color(rgb(theme::DIVIDER))
                        .bg(rgb(theme::CARD))
                        .shadow_lg()
                        .occlude()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_scroll_wheel(|_, window, cx| {
                            window.prevent_default();
                            cx.stop_propagation();
                        })
                        .child(list),
                )
                .with_priority(3),
            );
        }
        wrap
    }

    fn tile_ref_anchor_control(
        &self,
        action_index: usize,
        field_key: &'static str,
        anchor: &str,
        can_edit: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let is_open = self.tile_inspector.open_enum == Some((action_index, field_key));
        let trigger_id: SharedString = format!("tileref-{action_index}-{field_key}").into();
        let mut wrap = div().relative().flex_1().min_w_0().child(
            div()
                .id(trigger_id)
                .flex()
                .items_center()
                .justify_between()
                .gap(ui(3.0))
                .h(ui(22.0))
                .w_full()
                .px(ui(6.0))
                .rounded(ui(4.0))
                .border_1()
                .border_color(rgb(if is_open {
                    theme::BLUE_TRACK
                } else {
                    theme::DIVIDER
                }))
                .bg(rgb(theme::CANVAS))
                .when(can_edit, |btn| {
                    btn.cursor_pointer()
                        .hover(|s| s.bg(rgb(theme::HOVER)))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |editor, _, _, cx| {
                            editor.tile_inspector.add_menu_open = false;
                            if editor.tile_inspector.open_enum == Some((action_index, field_key)) {
                                editor.tile_inspector.open_enum = None;
                            } else {
                                editor.tile_inspector.open_enum = Some((action_index, field_key));
                            }
                            cx.notify();
                        }))
                })
                .child(
                    div()
                        .truncate()
                        .font_family(theme::MONO)
                        .text_size(ui(10.5))
                        .text_color(rgb(theme::VALUE))
                        .child(anchor.to_owned()),
                )
                .child(icon("chevron-down", 9.5, theme::MUTED)),
        );

        if is_open && can_edit {
            let mut list = div()
                .flex()
                .flex_col()
                .p(ui(3.0))
                .gap(ui(1.0));
            for &opt in TILE_REF_ANCHORS {
                let selected = anchor == opt;
                list = list.child(enum_option_row(
                    SharedString::from(format!("tileref-opt-{action_index}-{field_key}-{opt}")),
                    opt,
                    selected,
                    None,
                    cx.listener(move |editor, _, _, cx| {
                        editor.set_action_tile_ref_anchor(action_index, field_key, opt, cx);
                    }),
                ));
            }
            wrap = wrap.child(
                deferred(
                    div()
                        .id(SharedString::from(format!("tileref-pop-{action_index}-{field_key}")))
                        .absolute()
                        .top(ui(24.0))
                        .left_0()
                        .right_0()
                        .rounded(px(theme::RADIUS))
                        .border_1()
                        .border_color(rgb(theme::DIVIDER))
                        .bg(rgb(theme::CARD))
                        .shadow_lg()
                        .occlude()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_scroll_wheel(|_, window, cx| {
                            window.prevent_default();
                            cx.stop_propagation();
                        })
                        .child(list),
                )
                .with_priority(3),
            );
        }
        wrap
    }

    fn event_icon_slot(&self, kind: Option<EventIconKind>) -> Div {
        let mut slot = div()
            .flex()
            .flex_shrink_0()
            .size(ui(15.0))
            .items_center()
            .justify_center();
        if let Some(kind) = kind {
            slot = slot.child(self.event_icon_view(kind));
        }
        slot
    }

    fn event_icon_view(&self, kind: EventIconKind) -> Div {
        let image = match kind {
            EventIconKind::SpeedUp => self.tile_inspector.icons.rabbit.clone(),
            EventIconKind::SlowDown => self.tile_inspector.icons.snail.clone(),
            EventIconKind::TwirlCw => self.tile_inspector.icons.twirl_cw.clone(),
            EventIconKind::TwirlCcw => self.tile_inspector.icons.twirl_ccw.clone(),
            EventIconKind::Checkpoint => {
                return div()
                    .flex()
                    .flex_shrink_0()
                    .size(ui(14.0))
                    .items_center()
                    .justify_center()
                    .child(icon("event-checkpoint", 11.5, CHECKPOINT_TEAL));
            }
            EventIconKind::Pause => {
                return div()
                    .flex()
                    .flex_shrink_0()
                    .size(ui(14.0))
                    .items_center()
                    .justify_center()
                    .child(icon("pause", 11.0, theme::ORB_BLUE));
            }
        };
        if let Some(image) = image {
            div().flex_shrink_0().size(ui(14.0)).child(
                canvas(
                    |_, _, _| (),
                    move |bounds, (), window, _| {
                        let _ = window.paint_image(
                            bounds,
                            Default::default(),
                            image.clone(),
                            0,
                            false,
                        );
                    },
                )
                .size_full(),
            )
        } else {
            div().flex_shrink_0().size(ui(14.0))
        }
    }
}

struct EventCardItem<'a> {
    action_index: usize,
    event_type: &'a str,
    icon: Option<EventIconKind>,
    action: &'a Map<String, Value>,
}

fn collect_floor_actions(source: &Value, target_floor: usize) -> Vec<EventCardItem<'_>> {
    let mut bpm = source
        .get("settings")
        .and_then(|s| s.get("bpm"))
        .and_then(Value::as_f64)
        .filter(|v| *v > 0.0)
        .unwrap_or(120.0);
    let mut clockwise = true;
    let mut result = Vec::new();
    let Some(actions) = source.get("actions").and_then(Value::as_array) else {
        return result;
    };
    for (index, raw) in actions.iter().enumerate() {
        let Some(map) = raw.as_object() else {
            continue;
        };
        if map.get("active") == Some(&Value::Bool(false)) {
            continue;
        }
        let Some(floor) = map.get("floor").and_then(Value::as_u64) else {
            continue;
        };
        let event_type = action_event_type(map);
        let mut computed_icon = None;
        match event_type {
            "SetSpeed" => {
                let next_bpm = apply_speed_event(bpm, map);
                computed_icon = Some(if next_bpm < bpm - 1e-6 {
                    EventIconKind::SlowDown
                } else {
                    EventIconKind::SpeedUp
                });
                bpm = next_bpm;
            }
            "Twirl" => {
                clockwise = !clockwise;
                computed_icon = Some(if clockwise {
                    EventIconKind::TwirlCw
                } else {
                    EventIconKind::TwirlCcw
                });
            }
            "Checkpoint" => computed_icon = Some(EventIconKind::Checkpoint),
            "Pause" => computed_icon = Some(EventIconKind::Pause),
            _ => {}
        }
        if floor as usize == target_floor {
            result.push(EventCardItem {
                action_index: index,
                event_type,
                icon: computed_icon,
                action: map,
            });
        }
    }
    result
}

pub(super) fn effective_bpm_at_floor(source: &Value, target_floor: usize) -> f64 {
    let mut bpm = source
        .get("settings")
        .and_then(|s| s.get("bpm"))
        .and_then(Value::as_f64)
        .filter(|v| *v > 0.0)
        .unwrap_or(120.0);
    let Some(actions) = source.get("actions").and_then(Value::as_array) else {
        return bpm;
    };
    for raw in actions {
        let Some(map) = raw.as_object() else {
            continue;
        };
        let Some(floor) = map.get("floor").and_then(Value::as_u64) else {
            continue;
        };
        if floor as usize > target_floor {
            continue;
        }
        if action_event_type(map) == "SetSpeed" {
            bpm = apply_speed_event(bpm, map);
        }
    }
    bpm
}

fn apply_speed_event(current_bpm: f64, map: &Map<String, Value>) -> f64 {
    let speed_type = map
        .get("speed_type")
        .or_else(|| map.get("speedType"))
        .and_then(Value::as_str)
        .unwrap_or("bpm");
    if speed_type.eq_ignore_ascii_case("multiplier") {
        let mult = map
            .get("bpm_multiplier")
            .or_else(|| map.get("bpmMultiplier"))
            .and_then(Value::as_f64)
            .unwrap_or(1.0);
        if mult > 0.0 {
            current_bpm * mult
        } else {
            current_bpm
        }
    } else {
        let next = map
            .get("beats_per_minute")
            .or_else(|| map.get("beatsPerMinute"))
            .and_then(Value::as_f64)
            .unwrap_or(current_bpm);
        if next > 0.0 { next } else { current_bpm }
    }
}

fn action_event_type(map: &Map<String, Value>) -> &str {
    map.get("event_type")
        .or_else(|| map.get("eventType"))
        .and_then(Value::as_str)
        .unwrap_or("Unknown")
}

fn default_event_icon(event_type: &str) -> Option<EventIconKind> {
    match event_type {
        "SetSpeed" => Some(EventIconKind::SpeedUp),
        "Twirl" => Some(EventIconKind::TwirlCcw),
        "Checkpoint" => Some(EventIconKind::Checkpoint),
        "Pause" => Some(EventIconKind::Pause),
        _ => None,
    }
}

fn event_summary(event_type: &str, action: &Map<String, Value>) -> String {
    match event_type {
        "SetSpeed" => {
            let st = action
                .get("speed_type")
                .and_then(Value::as_str)
                .unwrap_or("bpm");
            if st == "multiplier" {
                let m = action
                    .get("bpm_multiplier")
                    .and_then(Value::as_f64)
                    .unwrap_or(1.0);
                format!("×{}", format_number(m))
            } else {
                let bpm = action
                    .get("beats_per_minute")
                    .and_then(Value::as_f64)
                    .unwrap_or(120.0);
                format!("{} BPM", format_number(bpm))
            }
        }
        "Checkpoint" => {
            let offset = action
                .get("tile_offset")
                .and_then(Value::as_i64)
                .unwrap_or(0);
            if offset == 0 {
                String::new()
            } else {
                format!("{offset:+}")
            }
        }
        "Pause" => action
            .get("duration")
            .and_then(Value::as_f64)
            .map(|d| format!("{} 拍", format_number(d)))
            .unwrap_or_default(),
        "SetFilter" => action
            .get("filter")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        "MoveCamera" => {
            let mut parts = Vec::new();
            if let Some(rot) = action.get("rotation").and_then(Value::as_f64) {
                parts.push(format!("{}°", format_number(rot)));
            }
            if let Some(zoom) = action.get("zoom").and_then(Value::as_f64) {
                parts.push(format!("{}%", format_number(zoom)));
            }
            parts.join(" ")
        }
        "ShakeScreen" => action
            .get("strength")
            .and_then(Value::as_f64)
            .map(|s| format!("强度 {}", format_number(s)))
            .unwrap_or_default(),
        _ => String::new(),
    }
}

fn visible_param_specs(event_type: &str, action: &Map<String, Value>) -> Vec<ParamSpec> {
    let all = event_param_specs(event_type);
    if event_type == "SetSpeed" {
        let is_mult = action
            .get("speed_type")
            .and_then(Value::as_str)
            .is_some_and(|v| v.eq_ignore_ascii_case("multiplier"));
        return all
            .iter()
            .copied()
            .filter(|spec| {
                if is_mult {
                    spec.key != "beats_per_minute"
                } else {
                    spec.key != "bpm_multiplier"
                }
            })
            .collect();
    }
    all.to_vec()
}

fn is_required_field(event_type: &str, key: &str) -> bool {
    matches!(
        (event_type, key),
        ("SetSpeed", "beats_per_minute" | "bpm_multiplier")
    )
}

fn event_param_specs(event_type: &str) -> &'static [ParamSpec] {
    match event_type {
        "SetSpeed" => &[
            ParamSpec {
                key: "speed_type",
                label: "速度类型",
                kind: ParamKind::Enum {
                    options: SPEED_TYPES,
                    optional: false,
                },
            },
            ParamSpec {
                key: "beats_per_minute",
                label: "目标 BPM",
                kind: ParamKind::Number {
                    placeholder: "120",
                    integer: false,
                },
            },
            ParamSpec {
                key: "bpm_multiplier",
                label: "倍率",
                kind: ParamKind::Number {
                    placeholder: "1.0",
                    integer: false,
                },
            },
            ParamSpec {
                key: "angle_offset",
                label: "角度偏移",
                kind: ParamKind::Number {
                    placeholder: "0",
                    integer: false,
                },
            },
        ],
        "Twirl" => &[],
        "Checkpoint" => &[ParamSpec {
            key: "tile_offset",
            label: "砖偏移",
            kind: ParamKind::Number {
                placeholder: "0",
                integer: true,
            },
        }],
        "Pause" => &[
            ParamSpec {
                key: "duration",
                label: "时长(拍)",
                kind: ParamKind::Number {
                    placeholder: "1",
                    integer: false,
                },
            },
            ParamSpec {
                key: "countdown_ticks",
                label: "倒计时拍",
                kind: ParamKind::Number {
                    placeholder: "0",
                    integer: true,
                },
            },
        ],
        "MoveCamera" => &[
            ParamSpec {
                key: "duration",
                label: "时长(拍)",
                kind: ParamKind::Number {
                    placeholder: "1",
                    integer: false,
                },
            },
            ParamSpec {
                key: "relative_to",
                label: "相对目标",
                kind: ParamKind::Enum {
                    options: CAMERA_RELATIVE_TO,
                    optional: true,
                },
            },
            ParamSpec {
                key: "position",
                label: "位置 X/Y",
                kind: ParamKind::Vec2 {
                    x_placeholder: "x",
                    y_placeholder: "y",
                },
            },
            ParamSpec {
                key: "rotation",
                label: "旋转角度",
                kind: ParamKind::Number {
                    placeholder: "0",
                    integer: false,
                },
            },
            ParamSpec {
                key: "zoom",
                label: "缩放(%)",
                kind: ParamKind::Number {
                    placeholder: "100",
                    integer: false,
                },
            },
            ParamSpec {
                key: "ease",
                label: "缓动",
                kind: ParamKind::Enum {
                    options: SUPPORTED_EASES,
                    optional: true,
                },
            },
            ParamSpec {
                key: "angle_offset",
                label: "角度偏移",
                kind: ParamKind::Number {
                    placeholder: "0",
                    integer: false,
                },
            },
            ParamSpec {
                key: "player_roll",
                label: "玩家滚转",
                kind: ParamKind::Number {
                    placeholder: "0",
                    integer: false,
                },
            },
            ParamSpec {
                key: "player_fov_offset",
                label: "玩家 FOV",
                kind: ParamKind::Number {
                    placeholder: "0",
                    integer: false,
                },
            },
            ParamSpec {
                key: "dont_disable",
                label: "不禁用",
                kind: ParamKind::Bool { default: false },
            },
            ParamSpec {
                key: "min_vfx_only",
                label: "仅低特效",
                kind: ParamKind::Bool { default: false },
            },
            ParamSpec {
                key: "event_tag",
                label: "事件标签",
                kind: ParamKind::Text { placeholder: "—" },
            },
        ],
        "ShakeScreen" => &[
            ParamSpec {
                key: "duration",
                label: "时长(拍)",
                kind: ParamKind::Number {
                    placeholder: "0.5",
                    integer: false,
                },
            },
            ParamSpec {
                key: "strength",
                label: "强度",
                kind: ParamKind::Number {
                    placeholder: "100",
                    integer: false,
                },
            },
            ParamSpec {
                key: "intensity",
                label: "频率",
                kind: ParamKind::Number {
                    placeholder: "100",
                    integer: false,
                },
            },
            ParamSpec {
                key: "fade_out",
                label: "淡出",
                kind: ParamKind::Bool { default: true },
            },
            ParamSpec {
                key: "ease",
                label: "缓动",
                kind: ParamKind::Enum {
                    options: SUPPORTED_EASES,
                    optional: true,
                },
            },
            ParamSpec {
                key: "angle_offset",
                label: "角度偏移",
                kind: ParamKind::Number {
                    placeholder: "0",
                    integer: false,
                },
            },
            ParamSpec {
                key: "player_strength",
                label: "玩家震幅",
                kind: ParamKind::Number {
                    placeholder: "—",
                    integer: false,
                },
            },
            ParamSpec {
                key: "event_tag",
                label: "事件标签",
                kind: ParamKind::Text { placeholder: "—" },
            },
        ],
        "Flash" => &[
            ParamSpec {
                key: "duration",
                label: "时长(拍)",
                kind: ParamKind::Number {
                    placeholder: "1",
                    integer: false,
                },
            },
            ParamSpec {
                key: "plane",
                label: "层级",
                kind: ParamKind::Enum {
                    options: FLASH_PLANES,
                    optional: true,
                },
            },
            ParamSpec {
                key: "start_color",
                label: "起始颜色",
                kind: ParamKind::Color {
                    placeholder: "ffffff",
                },
            },
            ParamSpec {
                key: "start_opacity",
                label: "起始不透明",
                kind: ParamKind::Number {
                    placeholder: "80",
                    integer: false,
                },
            },
            ParamSpec {
                key: "end_color",
                label: "结束颜色",
                kind: ParamKind::Color {
                    placeholder: "ffffff",
                },
            },
            ParamSpec {
                key: "end_opacity",
                label: "结束不透明",
                kind: ParamKind::Number {
                    placeholder: "0",
                    integer: false,
                },
            },
            ParamSpec {
                key: "ease",
                label: "缓动",
                kind: ParamKind::Enum {
                    options: SUPPORTED_EASES,
                    optional: true,
                },
            },
            ParamSpec {
                key: "angle_offset",
                label: "角度偏移",
                kind: ParamKind::Number {
                    placeholder: "0",
                    integer: false,
                },
            },
            ParamSpec {
                key: "event_tag",
                label: "事件标签",
                kind: ParamKind::Text { placeholder: "—" },
            },
        ],
        "SetFilter" => &[
            ParamSpec {
                key: "filter",
                label: "滤镜类型",
                kind: ParamKind::Enum {
                    options: SUPPORTED_FILTERS,
                    optional: false,
                },
            },
            ParamSpec {
                key: "enabled",
                label: "启用",
                kind: ParamKind::Bool { default: true },
            },
            ParamSpec {
                key: "intensity",
                label: "强度",
                kind: ParamKind::Number {
                    placeholder: "100",
                    integer: false,
                },
            },
            ParamSpec {
                key: "duration",
                label: "时长(拍)",
                kind: ParamKind::Number {
                    placeholder: "0",
                    integer: false,
                },
            },
            ParamSpec {
                key: "ease",
                label: "缓动",
                kind: ParamKind::Enum {
                    options: SUPPORTED_EASES,
                    optional: true,
                },
            },
            ParamSpec {
                key: "disable_others",
                label: "关闭其他",
                kind: ParamKind::Bool { default: false },
            },
            ParamSpec {
                key: "angle_offset",
                label: "角度偏移",
                kind: ParamKind::Number {
                    placeholder: "0",
                    integer: false,
                },
            },
            ParamSpec {
                key: "event_tag",
                label: "事件标签",
                kind: ParamKind::Text { placeholder: "—" },
            },
        ],
        "Bloom" => &[
            ParamSpec {
                key: "enabled",
                label: "启用",
                kind: ParamKind::Bool { default: true },
            },
            ParamSpec {
                key: "threshold",
                label: "阈值",
                kind: ParamKind::Number {
                    placeholder: "50",
                    integer: false,
                },
            },
            ParamSpec {
                key: "intensity",
                label: "强度",
                kind: ParamKind::Number {
                    placeholder: "100",
                    integer: false,
                },
            },
            ParamSpec {
                key: "color",
                label: "颜色",
                kind: ParamKind::Color {
                    placeholder: "ffffff",
                },
            },
            ParamSpec {
                key: "duration",
                label: "时长(拍)",
                kind: ParamKind::Number {
                    placeholder: "0",
                    integer: false,
                },
            },
            ParamSpec {
                key: "ease",
                label: "缓动",
                kind: ParamKind::Enum {
                    options: SUPPORTED_EASES,
                    optional: true,
                },
            },
            ParamSpec {
                key: "angle_offset",
                label: "角度偏移",
                kind: ParamKind::Number {
                    placeholder: "0",
                    integer: false,
                },
            },
            ParamSpec {
                key: "event_tag",
                label: "事件标签",
                kind: ParamKind::Text { placeholder: "—" },
            },
        ],
        "PositionTrack" => &[
            ParamSpec {
                key: "position_offset",
                label: "偏移 X/Y",
                kind: ParamKind::Vec2 {
                    x_placeholder: "x",
                    y_placeholder: "y",
                },
            },
            ParamSpec {
                key: "relative_to",
                label: "相对锚点",
                kind: ParamKind::TileRef,
            },
            ParamSpec {
                key: "rotation",
                label: "旋转",
                kind: ParamKind::Number {
                    placeholder: "0",
                    integer: false,
                },
            },
            ParamSpec {
                key: "scale",
                label: "缩放(%)",
                kind: ParamKind::Number {
                    placeholder: "100",
                    integer: false,
                },
            },
            ParamSpec {
                key: "opacity",
                label: "不透明度",
                kind: ParamKind::Number {
                    placeholder: "100",
                    integer: false,
                },
            },
            ParamSpec {
                key: "just_this_tile",
                label: "仅此砖",
                kind: ParamKind::Bool { default: false },
            },
            ParamSpec {
                key: "editor_only",
                label: "仅编辑器",
                kind: ParamKind::Bool { default: false },
            },
            ParamSpec {
                key: "stick_to_floors",
                label: "贴合地砖",
                kind: ParamKind::Bool { default: false },
            },
        ],
        "MoveTrack" => &[
            ParamSpec {
                key: "start_tile",
                label: "起始砖",
                kind: ParamKind::TileRef,
            },
            ParamSpec {
                key: "end_tile",
                label: "结束砖",
                kind: ParamKind::TileRef,
            },
            ParamSpec {
                key: "gap_length",
                label: "间隔",
                kind: ParamKind::Number {
                    placeholder: "0",
                    integer: false,
                },
            },
            ParamSpec {
                key: "duration",
                label: "时长(拍)",
                kind: ParamKind::Number {
                    placeholder: "1",
                    integer: false,
                },
            },
            ParamSpec {
                key: "position_offset",
                label: "偏移 X/Y",
                kind: ParamKind::Vec2 {
                    x_placeholder: "x",
                    y_placeholder: "y",
                },
            },
            ParamSpec {
                key: "rotation_offset",
                label: "旋转偏移",
                kind: ParamKind::Number {
                    placeholder: "0",
                    integer: false,
                },
            },
            ParamSpec {
                key: "scale",
                label: "缩放 X/Y",
                kind: ParamKind::Vec2 {
                    x_placeholder: "100",
                    y_placeholder: "100",
                },
            },
            ParamSpec {
                key: "opacity",
                label: "不透明度",
                kind: ParamKind::Number {
                    placeholder: "100",
                    integer: false,
                },
            },
            ParamSpec {
                key: "ease",
                label: "缓动",
                kind: ParamKind::Enum {
                    options: SUPPORTED_EASES,
                    optional: true,
                },
            },
            ParamSpec {
                key: "angle_offset",
                label: "角度偏移",
                kind: ParamKind::Number {
                    placeholder: "0",
                    integer: false,
                },
            },
            ParamSpec {
                key: "max_vfx_only",
                label: "仅高特效",
                kind: ParamKind::Bool { default: false },
            },
            ParamSpec {
                key: "event_tag",
                label: "事件标签",
                kind: ParamKind::Text { placeholder: "—" },
            },
        ],
        "ColorTrack" => &[
            ParamSpec {
                key: "track_color",
                label: "轨道颜色",
                kind: ParamKind::Color {
                    placeholder: "debb7b",
                },
            },
            ParamSpec {
                key: "track_color_type",
                label: "着色模式",
                kind: ParamKind::Enum {
                    options: TRACK_COLOR_TYPES,
                    optional: true,
                },
            },
            ParamSpec {
                key: "just_this_tile",
                label: "仅此砖",
                kind: ParamKind::Bool { default: false },
            },
        ],
        "AnimateTrack" => &[
            ParamSpec {
                key: "track_animation",
                label: "入场动画",
                kind: ParamKind::Enum {
                    options: TRACK_ANIMATIONS,
                    optional: true,
                },
            },
            ParamSpec {
                key: "track_disappear_animation",
                label: "离场动画",
                kind: ParamKind::Enum {
                    options: TRACK_DISAPPEAR_ANIMATIONS,
                    optional: true,
                },
            },
            ParamSpec {
                key: "beats_ahead",
                label: "提前拍数",
                kind: ParamKind::Number {
                    placeholder: "3",
                    integer: false,
                },
            },
            ParamSpec {
                key: "beats_behind",
                label: "滞后拍数",
                kind: ParamKind::Number {
                    placeholder: "4",
                    integer: false,
                },
            },
            ParamSpec {
                key: "just_this_tile",
                label: "仅此砖",
                kind: ParamKind::Bool { default: false },
            },
        ],
        "ChangeTrack" => &[
            ParamSpec {
                key: "track_color",
                label: "轨道颜色",
                kind: ParamKind::Color {
                    placeholder: "debb7b",
                },
            },
            ParamSpec {
                key: "track_color_type",
                label: "着色模式",
                kind: ParamKind::Enum {
                    options: TRACK_COLOR_TYPES,
                    optional: true,
                },
            },
            ParamSpec {
                key: "track_animation",
                label: "入场动画",
                kind: ParamKind::Enum {
                    options: TRACK_ANIMATIONS,
                    optional: true,
                },
            },
            ParamSpec {
                key: "track_disappear_animation",
                label: "离场动画",
                kind: ParamKind::Enum {
                    options: TRACK_DISAPPEAR_ANIMATIONS,
                    optional: true,
                },
            },
            ParamSpec {
                key: "beats_ahead",
                label: "提前拍数",
                kind: ParamKind::Number {
                    placeholder: "3",
                    integer: false,
                },
            },
            ParamSpec {
                key: "beats_behind",
                label: "滞后拍数",
                kind: ParamKind::Number {
                    placeholder: "4",
                    integer: false,
                },
            },
            ParamSpec {
                key: "just_this_tile",
                label: "仅此砖",
                kind: ParamKind::Bool { default: false },
            },
        ],
        "LightBridge" => &[
            ParamSpec {
                key: "start_tile",
                label: "起始砖",
                kind: ParamKind::TileRef,
            },
            ParamSpec {
                key: "end_tile",
                label: "结束砖",
                kind: ParamKind::TileRef,
            },
            ParamSpec {
                key: "gap_length",
                label: "间隔",
                kind: ParamKind::Number {
                    placeholder: "0",
                    integer: false,
                },
            },
            ParamSpec {
                key: "duration",
                label: "时长(拍)",
                kind: ParamKind::Number {
                    placeholder: "1",
                    integer: false,
                },
            },
            ParamSpec {
                key: "brightness",
                label: "亮度",
                kind: ParamKind::Number {
                    placeholder: "100",
                    integer: false,
                },
            },
            ParamSpec {
                key: "color",
                label: "颜色",
                kind: ParamKind::Color {
                    placeholder: "ffffff",
                },
            },
            ParamSpec {
                key: "turn_off",
                label: "关闭光桥",
                kind: ParamKind::Bool { default: false },
            },
            ParamSpec {
                key: "angle_offset",
                label: "角度偏移",
                kind: ParamKind::Number {
                    placeholder: "0",
                    integer: false,
                },
            },
        ],
        "CollectTrack" => &[
            ParamSpec {
                key: "start_tile",
                label: "起始砖",
                kind: ParamKind::TileRef,
            },
            ParamSpec {
                key: "end_tile",
                label: "结束砖",
                kind: ParamKind::TileRef,
            },
            ParamSpec {
                key: "gap_length",
                label: "间隔",
                kind: ParamKind::Number {
                    placeholder: "0",
                    integer: false,
                },
            },
            ParamSpec {
                key: "duration",
                label: "时长(拍)",
                kind: ParamKind::Number {
                    placeholder: "1",
                    integer: false,
                },
            },
            ParamSpec {
                key: "target_position",
                label: "目标 X/Y",
                kind: ParamKind::Vec2 {
                    x_placeholder: "x",
                    y_placeholder: "y",
                },
            },
            ParamSpec {
                key: "target_tile",
                label: "目标砖",
                kind: ParamKind::TileRef,
            },
            ParamSpec {
                key: "rotation",
                label: "旋转",
                kind: ParamKind::Number {
                    placeholder: "0",
                    integer: false,
                },
            },
            ParamSpec {
                key: "angle_offset",
                label: "角度偏移",
                kind: ParamKind::Number {
                    placeholder: "0",
                    integer: false,
                },
            },
        ],
        _ => &[],
    }
}

fn default_action(floor: usize, event_type: &str, current_bpm: f64) -> Value {
    match event_type {
        "SetSpeed" => json!({
            "floor": floor,
            "event_type": "SetSpeed",
            "speed_type": "bpm",
            "beats_per_minute": clean_json_number(current_bpm),
        }),
        "Twirl" => json!({ "floor": floor, "event_type": "Twirl" }),
        "Checkpoint" => json!({ "floor": floor, "event_type": "Checkpoint", "tile_offset": 0 }),
        "Pause" => json!({
            "floor": floor,
            "event_type": "Pause",
            "duration": 1.0,
            "countdown_ticks": 0,
        }),
        "MoveCamera" => json!({
            "floor": floor,
            "event_type": "MoveCamera",
            "duration": 1.0,
            "ease": "Linear",
        }),
        "ShakeScreen" => json!({
            "floor": floor,
            "event_type": "ShakeScreen",
            "duration": 0.5,
            "strength": 100.0,
            "intensity": 100.0,
            "fade_out": true,
        }),
        "Flash" => json!({
            "floor": floor,
            "event_type": "Flash",
            "duration": 1.0,
            "plane": "Foreground",
            "start_color": "ffffff",
            "start_opacity": 80.0,
            "end_color": "ffffff",
            "end_opacity": 0.0,
        }),
        "SetFilter" => json!({
            "floor": floor,
            "event_type": "SetFilter",
            "filter": "Grayscale",
            "enabled": true,
            "intensity": 100.0,
        }),
        "Bloom" => json!({
            "floor": floor,
            "event_type": "Bloom",
            "enabled": true,
            "threshold": 50.0,
            "intensity": 100.0,
            "color": "ffffff",
        }),
        "PositionTrack" => json!({
            "floor": floor,
            "event_type": "PositionTrack",
            "position_offset": [0.0, 0.0],
        }),
        "MoveTrack" => json!({
            "floor": floor,
            "event_type": "MoveTrack",
            "start_tile": [0, "ThisTile"],
            "end_tile": [0, "ThisTile"],
            "duration": 1.0,
            "ease": "Linear",
        }),
        "ColorTrack" => json!({
            "floor": floor,
            "event_type": "ColorTrack",
            "track_color": "debb7b",
            "track_color_type": "Single",
        }),
        "AnimateTrack" => json!({
            "floor": floor,
            "event_type": "AnimateTrack",
            "track_animation": "None",
            "track_disappear_animation": "None",
        }),
        "ChangeTrack" => json!({
            "floor": floor,
            "event_type": "ChangeTrack",
            "track_color": "debb7b",
            "track_color_type": "Single",
        }),
        "LightBridge" => json!({
            "floor": floor,
            "event_type": "LightBridge",
            "start_tile": [0, "ThisTile"],
            "end_tile": [0, "ThisTile"],
            "duration": 1.0,
            "brightness": 100.0,
        }),
        "CollectTrack" => json!({
            "floor": floor,
            "event_type": "CollectTrack",
            "start_tile": [0, "ThisTile"],
            "end_tile": [0, "ThisTile"],
            "duration": 1.0,
        }),
        _ => json!({ "floor": floor, "event_type": event_type }),
    }
}

fn format_action_param_slot(action: &Map<String, Value>, field: &str, slot: u8) -> String {
    let Some(value) = action.get(field) else {
        return String::new();
    };
    match value {
        Value::Number(num) => num.as_f64().map(format_number).unwrap_or_default(),
        Value::String(text) => text.clone(),
        Value::Array(items) => {
            if let Some(item) = items.get(usize::from(slot)) {
                match item {
                    Value::Number(num) => num.as_f64().map(format_number).unwrap_or_default(),
                    Value::String(text) => text.clone(),
                    _ => String::new(),
                }
            } else {
                String::new()
            }
        }
        _ => String::new(),
    }
}

fn current_tile_ref_anchor<'a>(action: &'a Map<String, Value>, field: &str) -> &'a str {
    action
        .get(field)
        .and_then(Value::as_array)
        .and_then(|arr| arr.get(1))
        .and_then(Value::as_str)
        .unwrap_or("ThisTile")
}

fn format_number(value: f64) -> String {
    if (value - value.round()).abs() < 1e-9 && value.abs() < 1e12 {
        format!("{}", value.round() as i64)
    } else {
        let mut s = format!("{value:.4}");
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
        s
    }
}

fn clean_json_number(value: f64) -> Value {
    if (value - value.round()).abs() < 1e-9 && value.abs() < 1e12 {
        json!(value.round() as i64)
    } else {
        json!(value)
    }
}

fn parse_hex_rgb(text: &str) -> Option<u32> {
    let hex = text.trim().trim_start_matches('#');
    if hex.len() >= 6 {
        u32::from_str_radix(&hex[..6], 16).ok()
    } else {
        None
    }
}

fn static_meta(label: &'static str, value: impl Into<SharedString>, numeric: bool) -> Div {
    div()
        .flex()
        .items_center()
        .gap(ui(8.0))
        .child(
            div()
                .w(ui(44.0))
                .flex_shrink_0()
                .text_size(ui(12.0))
                .text_color(rgb(theme::MUTED))
                .child(label),
        )
        .child(
            div()
                .min_w_0()
                .flex_1()
                .truncate()
                .text_color(rgb(if numeric {
                    theme::BLUE_TEXT
                } else {
                    theme::VALUE
                }))
                .when(numeric, |value| {
                    value
                        .font_family(theme::MONO)
                        .font_weight(FontWeight::MEDIUM)
                })
                .child(value.into()),
        )
}

fn param_scrub_step(field: &str, integer: bool) -> (f64, f32) {
    if integer {
        return (1.0, 6.0);
    }
    match field {
        "rotation" | "rotation_offset" | "angle_offset" | "zoom" | "beats_per_minute"
        | "player_roll" | "player_fov_offset" | "opacity" | "start_opacity" | "end_opacity"
        | "intensity" | "threshold" | "scale" => (1.0, 4.0),
        _ => (0.1, 4.0),
    }
}

fn format_scrub_value(value: f64, integer: bool) -> String {
    if integer || (value - value.round()).abs() < 1e-6 {
        let n = value.round() as i64;
        return n.to_string();
    }
    let rounded = (value * 1000.0).round() / 1000.0;
    let s = format!("{rounded:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn bounce_out(progress: f32) -> f32 {
    if progress < 1.0 / 2.75 {
        (2.75 * progress).powi(2)
    } else if progress < 2.0 / 2.75 {
        (2.75 * progress - 1.5).powi(2) + 0.75
    } else if progress < 2.5 / 2.75 {
        (2.75 * progress - 2.25).powi(2) + 0.9375
    } else {
        (2.75 * progress - 2.625).powi(2) + 0.984_375
    }
}

fn ease_value(name: &str, progress: f32) -> f32 {
    const OVERSHOOT: f32 = 1.70158;
    let progress = progress.clamp(0.0, 1.0);
    if progress <= 0.0 || progress >= 1.0 {
        return progress;
    }
    let name = match name {
        "Flash" => "Linear",
        "InFlash" => "InQuad",
        "OutFlash" => "OutQuad",
        "InOutFlash" => "InOutQuad",
        "Unset" => "OutQuad",
        other => other,
    };
    if name == "Linear" {
        return progress;
    }
    let elastic_phase = (1.0 / OVERSHOOT).asin();
    let (shape, span, reverse, p) = if let Some(rest) = name.strip_prefix("InOut") {
        let rev = progress >= 0.5;
        let local = if rev {
            (progress - 0.5) * 2.0
        } else {
            progress * 2.0
        };
        (rest, 0.5_f32, rev, local)
    } else if let Some(rest) = name.strip_prefix("Out") {
        (rest, 1.0_f32, true, progress)
    } else if let Some(rest) = name.strip_prefix("In") {
        (rest, 1.0_f32, false, progress)
    } else {
        return progress;
    };
    let fraction = if reverse { 1.0 - p } else { p };
    let value = match shape {
        "Sine" => 1.0 - (fraction * std::f32::consts::FRAC_PI_2).cos(),
        "Quad" => fraction.powi(2),
        "Cubic" => fraction.powi(3),
        "Quart" => fraction.powi(4),
        "Quint" => fraction.powi(5),
        "Expo" => 2.0_f32.powf(10.0 * (fraction - 1.0)),
        "Circ" => 1.0 - (1.0 - fraction * fraction).max(0.0).sqrt(),
        "Elastic" => {
            let period = if span == 1.0 { 0.3 } else { 0.45 };
            if reverse {
                let wave = (p * std::f32::consts::TAU / period - elastic_phase).sin();
                return 1.0 + span * OVERSHOOT * 2.0_f32.powf(-10.0 * p) * wave;
            }
            let shifted = fraction - 1.0;
            let wave = (shifted * std::f32::consts::TAU / period - elastic_phase).sin();
            -OVERSHOOT * 2.0_f32.powf(10.0 * shifted) * wave
        }
        "Back" => {
            let s = if span == 1.0 {
                OVERSHOOT
            } else {
                1.525 * OVERSHOOT
            };
            fraction * fraction * ((s + 1.0) * fraction - s)
        }
        "Bounce" => 1.0 - bounce_out(1.0 - fraction),
        _ => fraction,
    };
    if reverse {
        1.0 - span * value
    } else {
        span * value
    }
}

fn ease_curve_icon(name: impl Into<SharedString>, color: Hsla) -> Div {
    let name: SharedString = name.into();
    div()
        .size(ui(14.0))
        .flex_shrink_0()
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, (), window, _| {
                    let w = f32::from(bounds.size.width);
                    let h = f32::from(bounds.size.height);
                    if w <= 1.0 || h <= 1.0 {
                        return;
                    }
                    let left = f32::from(bounds.left());
                    let top = f32::from(bounds.top());
                    let pad_x = (w * 0.1).max(1.0);
                    let x0 = left + pad_x;
                    let x1 = left + w - pad_x;
                    let y_bot = top + h * 0.78;
                    let y_top = top + h * 0.22;

                    const SAMPLES: usize = 32;
                    let mut curve = PathBuilder::stroke(px(1.35));
                    for i in 0..=SAMPLES {
                        let t = i as f32 / SAMPLES as f32;
                        let v = ease_value(name.as_ref(), t).clamp(-0.35, 1.35);
                        let pt = point(px(x0 + (x1 - x0) * t), px(y_bot - (y_bot - y_top) * v));
                        if i == 0 {
                            curve.move_to(pt);
                        } else {
                            curve.line_to(pt);
                        }
                    }
                    path(window, curve, color);
                },
            )
            .size_full(),
        )
}

fn enum_option_row(
    id: SharedString,
    label: &'static str,
    selected: bool,
    ease_curve: Option<&'static str>,
    click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let mut row = div()
        .id(id)
        .flex()
        .items_center()
        .gap(ui(6.0))
        .h(ui(22.0))
        .px(ui(6.0))
        .rounded(ui(3.0))
        .cursor_pointer()
        .when(selected, |row| row.bg(tone(theme::BLUE, 0.22)))
        .hover(move |s| {
            s.bg(if selected {
                tone(theme::BLUE, 0.30)
            } else {
                rgb(theme::HOVER).into()
            })
        })
        .active(|s| s.bg(rgb(theme::PRESSED)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(click);
    if let Some(ease) = ease_curve {
        let color = if selected {
            rgb(theme::BRIGHT).into()
        } else {
            tone(theme::BLUE_TEXT, 0.85)
        };
        row = row.child(ease_curve_icon(ease, color));
    }
    row.child(
        div()
            .flex_1()
            .min_w_0()
            .truncate()
            .font_family(theme::MONO)
            .text_size(ui(11.0))
            .text_color(rgb(if selected { theme::BRIGHT } else { theme::TEXT }))
            .child(label),
    )
}
