use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use serde_json::Value;

pub const DEFAULT_COUNT_IN: i64 = 4;
pub const CHART_SOUND_PREFIX: &str = "adrb.chart.";
pub const TILE_SIZE: f64 = 1.5;
pub const TILE_HALF_WIDTH: f64 = 0.4125 / 1.5;
pub const BACKGROUND_TIME_STEPS: i64 = (1 << 14) - 1;

pub const CLOCK_RATE: i64 = 256;
pub const CLOCK_ZERO: i64 = 8 * CLOCK_RATE;
pub const TRACK_CHART_BASE: usize = 16;
pub const TRACK_WORD_BASE: usize = 128;
pub const TRACK_FLOOR_BASE: usize = 1 << 18;
pub const CLOCK_MAX: i64 = (1 << 24) / TRACK_WORD_BASE as i64 - 1;

pub const COUNTERCLOCKWISE_MARK: i64 = 1;
pub const CHECKPOINT_MARK: i64 = 2;
pub const SPEED_UP_MARK: i64 = 3;
pub const CLOCKWISE_MARK: i64 = 4;
pub const SLOW_DOWN_MARK: i64 = 5;
pub const PAUSE_MARK: i64 = 6;

pub const EFFECT_CHANNELS: [&str; 8] = [
    "appear",
    "disappear",
    "bridge",
    "flash",
    "collect",
    "flash_r",
    "flash_g",
    "flash_b",
];
const FLASH_COLOR_CHANNELS: [&str; 3] = ["flash_r", "flash_g", "flash_b"];
const APPEAR_TYPES: [&str; 3] = ["None", "Fade", "Extend"];
const DISAPPEAR_TYPES: [&str; 3] = ["None", "Fade", "Retract"];
const BRIDGE_FLASH_STEPS: usize = 5;

pub const EASE_NAMES: [&str; 36] = [
    "Unset",
    "Linear",
    "InSine",
    "OutSine",
    "InOutSine",
    "InQuad",
    "OutQuad",
    "InOutQuad",
    "InCubic",
    "OutCubic",
    "InOutCubic",
    "InQuart",
    "OutQuart",
    "InOutQuart",
    "InQuint",
    "OutQuint",
    "InOutQuint",
    "InExpo",
    "OutExpo",
    "InOutExpo",
    "InCirc",
    "OutCirc",
    "InOutCirc",
    "InElastic",
    "OutElastic",
    "InOutElastic",
    "InBack",
    "OutBack",
    "InOutBack",
    "InBounce",
    "OutBounce",
    "InOutBounce",
    "Flash",
    "InFlash",
    "OutFlash",
    "InOutFlash",
];

const EVENT_TYPES: &[&str] = &["SetSpeed", "Twirl", "Checkpoint", "Pause"];
const TRACK_APPEARANCE_TYPES: &[&str] = &["ColorTrack", "AnimateTrack", "ChangeTrack"];
const TRACK_EVENT_TYPES: &[&str] = &[
    "PositionTrack",
    "MoveTrack",
    "ColorTrack",
    "AnimateTrack",
    "ChangeTrack",
    "LightBridge",
    "CollectTrack",
];
const SCREEN_EFFECT_TYPES: &[&str] = &["Flash", "SetFilter", "Bloom"];
const CAMERA_EVENT_TYPES: &[&str] = &[
    "MoveCamera",
    "ShakeScreen",
    "RepeatEvents",
    "SetConditionalEvents",
    "SetInputEvent",
    "JerkCamera",
    "RestoreCamera",
    "SetCameraPulse",
    "RotateCamera",
];
const CAMERA_SETTING_FIELDS: &[&str] = &[
    "relative_to",
    "position",
    "rotation",
    "zoom",
    "pulse_on_floor",
    "start_cam_low_vfx",
    "legacy_cam_relative_to",
    "tile_shape",
    "player_rotation_and_shake",
    "player_pulse_on_floor",
    "camera_rotation_target",
    "camera_shake_target",
    "camera_pulse_target",
    "camera_size",
    "pulse_magnitude",
    "follow_speed_changes",
];

pub fn supports_terminal_event(kind: &str) -> bool {
    TRACK_EVENT_TYPES.contains(&kind)
        || SCREEN_EFFECT_TYPES.contains(&kind)
        || CAMERA_EVENT_TYPES.contains(&kind)
}

const REFERENCES: &[&str] = &[
    "Player",
    "Tile",
    "Global",
    "LastPosition",
    "LastPositionNoRotation",
];
const INPUT_TARGETS: &[&str] = &[
    "Any", "Action1", "Action2", "Confirm", "Up", "Down", "Left", "Right",
];
const INPUT_STATES: &[&str] = &["Down", "Up"];
const CAMERA_TARGETS: &[&str] = &["Arcade", "Player", "Both"];
const MOVEMENT_TYPES: &[&str] = &["MoveCamera", "ShakeScreen"];
const HIT_MOVEMENT_TYPES: &[&str] = &["JerkCamera", "RestoreCamera", "SetCameraPulse"];
const CONDITIONS: &[&[&str]] = &[
    &["perfect_tag"],
    &["early_perfect_tag", "hit_tag"],
    &["late_perfect_tag", "hit_tag"],
    &["very_early_tag", "barely_tag"],
    &["very_late_tag", "barely_tag"],
    &["too_early_tag", "miss_tag"],
    &["too_late_tag", "miss_tag"],
    &["loss_tag"],
    &["on_checkpoint_tag"],
];
const EMPTY_TAGS: &[&str] = &["", "NONE", "无", "無", "AUCUN", "ŽÁDNÝ", "NICHTS"];

const FLASH_PLANES: &[&str] = &["Background", "Foreground"];
const FILTERS: &[&str] = &[
    "Fisheye",
    "Waves",
    "LightWater",
    "Aberration",
    "Glitch",
    "MotionBlur",
    "Grayscale",
    "Sepia",
    "Invert",
    "Contrast",
    "Posterize",
    "Drawing",
    "OilPaint",
    "VHS",
    "Static",
    "Grain",
    "Compression",
    "EightiesTV",
    "Rain",
    "Blizzard",
    "PixelSnow",
];

/// 与 Python `round(x)` 完全一致的四舍六入五成双。
#[inline]
pub fn py_round(value: f64) -> i64 {
    value.round_ties_even() as i64
}

pub fn check_number(value: &Value, field: &str, minimum: Option<f64>) -> Result<f64, String> {
    let num = value
        .as_f64()
        .ok_or_else(|| format!("{field} must be a finite number"))?;
    if !num.is_finite() {
        return Err(format!("{field} must be a finite number"));
    }
    if let Some(min) = minimum
        && num < min
    {
        return Err(format!("{field} must be at least {min}"));
    }
    Ok(num)
}

pub fn check_integer(
    value: &Value,
    field: &str,
    minimum: i64,
    maximum: Option<i64>,
) -> Result<i64, String> {
    let i = value
        .as_i64()
        .ok_or_else(|| format!("{field} is out of range"))?;
    if i < minimum || maximum.is_some_and(|max| i > max) {
        return Err(format!("{field} is out of range"));
    }
    Ok(i)
}

fn check_bool(value: &Value, field: &str) -> Result<bool, String> {
    value
        .as_bool()
        .ok_or_else(|| format!("{field} must be a boolean"))
}

fn check_choice<'a>(value: &Value, choices: &[&'a str], field: &str) -> Result<&'a str, String> {
    if let Some(i) = value.as_i64()
        && i >= 0
        && (i as usize) < choices.len()
    {
        return Ok(choices[i as usize]);
    }
    if let Some(s) = value.as_str()
        && let Some(&matched) = choices.iter().find(|&&c| c == s)
    {
        return Ok(matched);
    }
    Err(format!("{field} is invalid: {value}"))
}

fn check_vector(value: &Value, field: &str) -> Result<(Option<f64>, Option<f64>), String> {
    if value.is_number() {
        let num = check_number(value, field, None)?;
        return Ok((Some(num), Some(num)));
    }
    let arr = value
        .as_array()
        .filter(|a| a.len() == 2)
        .ok_or_else(|| format!("{field} must have two coordinates"))?;
    let x = if arr[0].is_null() {
        None
    } else {
        Some(check_number(&arr[0], field, None)?)
    };
    let y = if arr[1].is_null() {
        None
    } else {
        Some(check_number(&arr[1], field, None)?)
    };
    Ok((x, y))
}

pub fn ease_index(name: &str) -> Result<usize, String> {
    EASE_NAMES
        .iter()
        .position(|&e| e == name)
        .ok_or_else(|| format!("unknown ease name: {name}"))
}

#[derive(Clone, Debug)]
pub struct Arc {
    pub sweep: f64,
    pub start: f64,
    pub motion_start: f64,
    pub target: f64,
    pub beat: f64,
    pub initial_beat: f64,
    pub speed_parts: Vec<(f64, f64, f64)>,
    pub countdown: i64,
    pub auto: bool,
}

impl Arc {
    #[allow(clippy::too_many_arguments)]
    fn new(
        turn: f64,
        clockwise: i32,
        start: f64,
        motion_start: f64,
        changes: &[(f64, f64)],
        countdown: i64,
        auto: bool,
    ) -> Self {
        let sweep = f64::from(clockwise) * turn;
        let mut at = motion_start;
        let mut speed_parts = Vec::with_capacity(changes.len());
        let initial_beat = 60.0 / changes[0].1;
        for i in 0..changes.len() {
            let (angle, bpm) = changes[i];
            let end = changes.get(i + 1).map_or(turn, |&(a, _)| a);
            speed_parts.push((at, angle, bpm * 3.0));
            at += (end - angle) / (bpm * 3.0);
        }
        let target = at;
        let beat = 60.0 / changes.last().unwrap().1;
        Self {
            sweep,
            start,
            motion_start,
            target,
            beat,
            initial_beat,
            speed_parts,
            countdown,
            auto,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Chart {
    pub path: String,
    pub id: String,
    pub artist: String,
    pub length: usize,
    pub count_in: i64,
    pub separate_countdown_time: bool,
    pub base_beat: f64,
    pub camera_settings: serde_json::Map<String, Value>,
    pub track_settings: serde_json::Map<String, Value>,
    pub track_actions: Vec<Value>,
    pub camera_actions: Vec<Value>,
    pub screen_actions: Vec<Value>,
    pub has_camera: bool,
    pub arcs: Vec<Arc>,
    pub tiles: Vec<(f64, f64)>,
    pub directions: Vec<f64>,
    pub marks: BTreeMap<usize, i64>,
    pub checkpoints: BTreeSet<usize>,
    pub first_step: usize,
    pub note_count: usize,
    pub source_music: String,
    pub music: Vec<(usize, f64, String)>,
    pub background: Option<(String, f64)>,
}

impl Chart {
    pub fn compile(module_path: &str, data: &Value) -> Result<Self, String> {
        let id = module_path.rsplit('.').next().unwrap_or(module_path).to_owned();
        Self::compile_inner(module_path, &id, data)
            .map_err(|err| format!("{module_path}: {err}"))
    }

    fn compile_inner(module_path: &str, id: &str, data: &Value) -> Result<Self, String> {
        let obj = data.as_object().ok_or("chart must be an object")?;
        let settings = obj
            .get("settings")
            .and_then(Value::as_object)
            .ok_or("missing settings")?;
        let artist = match settings.get("artist") {
            None => String::new(),
            Some(v) => v
                .as_str()
                .ok_or("settings.artist must be a string")?
                .to_owned(),
        };
        let background = match settings.get("background") {
            None | Some(Value::Null) => None,
            Some(v) => {
                let pair = v
                    .as_array()
                    .filter(|arr| arr.len() == 2)
                    .ok_or("settings.background must be a 2-item pair")?;
                let bg_name = pair[0]
                    .as_str()
                    .filter(|s| crate::builder::assets::is_valid_shader_name(s))
                    .ok_or("settings.background[0] must be a valid background identifier")?;
                let bg_duration = check_number(&pair[1], "settings.background[1]", Some(0.0))?;
                if bg_duration <= 0.0 {
                    return Err("settings.background[1] must be positive".into());
                }
                Some((bg_name.to_owned(), bg_duration))
            }
        };

        let raw_angles = obj
            .get("angle_data")
            .and_then(Value::as_array)
            .ok_or("missing angle_data")?;
        let mut angles = Vec::with_capacity(raw_angles.len());
        for (i, val) in raw_angles.iter().enumerate() {
            angles.push(check_number(val, &format!("angle_data[{i}]"), None)?);
        }
        let first_direction = angles
            .iter()
            .copied()
            .find(|&a| a != 999.0)
            .ok_or("angle_data requires at least one playable angle")?;
        let length = angles.len();
        let mut offset = match settings.get("offset") {
            None => 0.0,
            Some(v) => check_number(v, "settings.offset", None)?,
        } / 1000.0;
        let count_in = match settings.get("countdown_ticks") {
            None => DEFAULT_COUNT_IN,
            Some(v) => check_integer(v, "settings.countdown_ticks", 0, None)?,
        };
        let separate_countdown_time = match settings.get("separate_countdown_time") {
            None => true,
            Some(v) => check_bool(v, "settings.separate_countdown_time")?,
        };
        let bpm_val = settings.get("bpm").ok_or("missing settings.bpm")?;
        let mut bpm = check_number(bpm_val, "settings.bpm", Some(0.0))?;
        if !(0.0 < bpm * 3.0 && (bpm * 3.0).is_finite()) || (60.0 / bpm).is_infinite() {
            return Err("settings.bpm must be positive and finite".into());
        }
        let base_beat = 60.0 / bpm;
        if !separate_countdown_time {
            offset += (count_in as f64) * base_beat;
        }

        let mut camera_settings = serde_json::Map::new();
        for &key in CAMERA_SETTING_FIELDS {
            if let Some(v) = settings.get(key) {
                camera_settings.insert(key.to_owned(), v.clone());
            }
        }
        let mut track_settings = serde_json::Map::new();
        for &key in &["tile_shape", "stick_to_floors"] {
            if let Some(v) = settings.get(key) {
                track_settings.insert(key.to_owned(), v.clone());
            }
        }

        let mut track_actions = Vec::new();
        let mut camera_actions = Vec::new();
        let mut screen_actions = Vec::new();
        let mut events: Vec<Vec<&Value>> = vec![Vec::new(); length];

        if let Some(actions) = obj.get("actions").and_then(Value::as_array) {
            for action in actions {
                let kind = action
                    .get("event_type")
                    .and_then(Value::as_str)
                    .ok_or("action missing event_type")?;
                let floor_val = action.get("floor").ok_or("action missing floor")?;
                let active = action
                    .get("active")
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                if TRACK_EVENT_TYPES.contains(&kind) {
                    check_integer(floor_val, &format!("{kind}.floor"), 0, Some(length as i64))?;
                    if active {
                        track_actions.push(action.clone());
                    }
                    continue;
                }
                if SCREEN_EFFECT_TYPES.contains(&kind) {
                    check_integer(floor_val, &format!("{kind}.floor"), 0, Some(length as i64))?;
                    if active {
                        screen_actions.push(action.clone());
                    }
                    continue;
                }
                if CAMERA_EVENT_TYPES.contains(&kind) {
                    check_integer(floor_val, &format!("{kind}.floor"), 0, Some(length as i64))?;
                    if active {
                        camera_actions.push(action.clone());
                    }
                    continue;
                }
                let floor = check_integer(
                    floor_val,
                    &format!("{kind}.floor"),
                    0,
                    Some((length as i64) - 1),
                )? as usize;
                if !EVENT_TYPES.contains(&kind) {
                    return Err(format!("floor {floor}: unsupported event {kind}"));
                }
                events[floor].push(action);
            }
        }

        let has_camera = !camera_settings.is_empty()
            || camera_actions.iter().any(|action| {
                action.get("event_type").and_then(Value::as_str) != Some("RepeatEvents")
                    || screen_actions.is_empty()
            });

        let mut arcs = Vec::with_capacity(length);
        let mut tiles = Vec::with_capacity(length + 1);
        tiles.push((0.0, 0.0));
        let mut directions = Vec::with_capacity(length);
        let mut marks = BTreeMap::new();
        let mut raw_checkpoint_targets = BTreeMap::new();
        let mut previous = first_direction.rem_euclid(360.0);
        let mut clockwise: i32 = 1;
        let mut target = offset - base_beat;

        for (floor, &raw_angle) in angles.iter().enumerate() {
            let heading = (previous + 180.0).rem_euclid(360.0);
            let auto = raw_angle == 999.0;
            let direction = if auto {
                heading
            } else {
                raw_angle.rem_euclid(360.0)
            };
            let floor_actions = &events[floor];
            let twirls = floor_actions
                .iter()
                .filter(|a| a.get("event_type").and_then(Value::as_str) == Some("Twirl"))
                .count();
            if twirls % 2 == 1 {
                clockwise = -clockwise;
                marks.insert(
                    floor,
                    if clockwise == 1 {
                        CLOCKWISE_MARK
                    } else {
                        COUNTERCLOCKWISE_MARK
                    },
                );
            }

            let mut pause = 0.0;
            let mut countdown = 0i64;
            for action in floor_actions {
                let kind = action.get("event_type").and_then(Value::as_str).unwrap();
                let field = format!("floor {floor} {kind}");
                if kind == "Checkpoint" {
                    let tile_offset = match action.get("tile_offset") {
                        None => 0,
                        Some(v) => check_integer(
                            v,
                            &format!("{field}.tile_offset"),
                            -(floor as i64),
                            Some((length as i64) - (floor as i64) - 1),
                        )?,
                    };
                    raw_checkpoint_targets.insert(floor, (floor as i64 + tile_offset) as usize);
                    marks.insert(floor, CHECKPOINT_MARK);
                }
                if kind == "Pause" {
                    if auto {
                        return Err(format!("{field} cannot start on a midspin"));
                    }
                    let dur_val = action
                        .get("duration")
                        .ok_or_else(|| format!("{field} missing duration"))?;
                    pause += check_number(dur_val, &format!("{field}.duration"), Some(0.0))?;
                    countdown = match action.get("countdown_ticks") {
                        None => 0,
                        Some(v) => check_integer(v, &format!("{field}.countdown_ticks"), 0, None)?,
                    };
                    marks.entry(floor).or_insert(PAUSE_MARK);
                }
            }

            let turn = if auto {
                0.0
            } else {
                let t = (f64::from(clockwise) * (heading - direction)).rem_euclid(360.0);
                if t == 0.0 { 360.0 } else { t }
            };
            let changes = Self::speed_changes(floor_actions, floor, turn, bpm)?;
            let new_bpm = changes.last().unwrap().1;
            if new_bpm != bpm && marks.get(&floor) != Some(&CHECKPOINT_MARK) {
                marks.insert(
                    floor,
                    if new_bpm > bpm {
                        SPEED_UP_MARK
                    } else {
                        SLOW_DOWN_MARK
                    },
                );
            }
            bpm = new_bpm;
            let elapsed_pause = pause * (60.0 / changes[0].1);
            let arc = Arc::new(
                turn,
                clockwise,
                target,
                target + elapsed_pause,
                &changes,
                countdown,
                auto,
            );
            if arc.target.is_infinite() {
                return Err(format!("floor {floor}: timing is out of range"));
            }
            target = arc.target;
            arcs.push(arc);

            let (x, y) = *tiles.last().unwrap();
            let rad = direction.to_radians();
            tiles.push((x + rad.cos(), y + rad.sin()));
            directions.push(direction);
            previous = direction;
        }

        let mut next_steps = vec![length; length + 1];
        if length >= 2 {
            for step in (0..=length - 2).rev() {
                next_steps[step] = if arcs[step + 1].auto {
                    next_steps[step + 1]
                } else {
                    step + 1
                };
            }
        }
        let first_step = if arcs[0].auto { next_steps[0] } else { 0 };
        let playable = arcs.iter().filter(|a| !a.auto).count();
        let note_count = if let Some(nc) = settings.get("note_count") {
            let n = check_integer(nc, "settings.note_count", 1, None)? as usize;
            if n != playable {
                return Err("settings.note_count does not match playable arcs".into());
            }
            n
        } else {
            playable
        };

        let mut checkpoint_targets = BTreeMap::new();
        let mut checkpoints = BTreeSet::new();
        for (trigger, step) in raw_checkpoint_targets {
            let resolved = if arcs[step].auto {
                next_steps[step]
            } else {
                step
            };
            checkpoint_targets.insert(trigger, resolved);
            checkpoints.insert(resolved);
        }
        if checkpoints.contains(&length) {
            return Err("checkpoint must resume at a playable floor".into());
        }

        let source_music = match settings.get("song_filename") {
            None => String::new(),
            Some(v) => v
                .as_str()
                .ok_or("settings.song_filename must be a string")?
                .to_owned(),
        };

        let mut chart = Self {
            path: module_path.to_owned(),
            id: id.to_owned(),
            artist,
            length,
            count_in,
            separate_countdown_time,
            base_beat,
            camera_settings,
            track_settings,
            track_actions,
            camera_actions,
            screen_actions,
            has_camera,
            arcs,
            tiles,
            directions,
            marks,
            checkpoints,
            first_step,
            note_count,
            source_music: source_music.clone(),
            music: Vec::new(),
            background,
        };

        if !source_music.is_empty() {
            if source_music.contains('/')
                || source_music.contains('\\')
                || !source_music.to_ascii_lowercase().ends_with(".ogg")
            {
                return Err("settings.song_filename must be an OGG filename".into());
            }
            if settings.contains_key("audio_segments") {
                return Err("settings uses both song_filename and audio_segments".into());
            }
            chart.music = chart.generated_music();
        } else {
            let timing = settings
                .get("audio_segment_timing")
                .and_then(Value::as_str)
                .unwrap_or("target");
            if timing != "target" && timing != "entry" {
                return Err("settings.audio_segment_timing must be target or entry".into());
            }
            let prefix = format!("{CHART_SOUND_PREFIX}{}.", chart.id);
            let segs = settings
                .get("audio_segments")
                .and_then(Value::as_array)
                .ok_or("missing settings.audio_segments")?;
            let mut music = Vec::with_capacity(segs.len());
            for item in segs {
                let pair = item
                    .as_array()
                    .filter(|p| p.len() == 2)
                    .ok_or("audio_segments item must be pair")?;
                let step = check_integer(
                    &pair[0],
                    "settings.audio_segments.floor",
                    0,
                    Some((length as i64) - 1),
                )? as usize;
                let sound = pair[1]
                    .as_str()
                    .ok_or("settings.audio_segments sound must be string")?;
                let at = if timing == "entry" {
                    chart.audio_entry_time(step)
                } else {
                    chart.arcs[step].target
                };
                let resolved_sound = if sound.starts_with(&prefix) {
                    format!("{prefix}{step}")
                } else {
                    sound.to_owned()
                };
                music.push((step, at, resolved_sound));
            }
            chart.music = music;
        }

        let starts: Vec<usize> = chart.music.iter().map(|(step, _, _)| *step).collect();
        let mut sorted_unique = starts.clone();
        sorted_unique.sort_unstable();
        sorted_unique.dedup();
        if starts != sorted_unique
            || chart
                .checkpoints
                .iter()
                .copied()
                .chain(std::iter::once(chart.first_step))
                .any(|step| !starts.contains(&step))
        {
            return Err(
                "audio segments must be ordered and include the start and every checkpoint".into(),
            );
        }

        Ok(chart)
    }

    fn speed_changes(
        actions: &[&Value],
        floor: usize,
        turn: f64,
        mut bpm: f64,
    ) -> Result<Vec<(f64, f64)>, String> {
        let mut changes = vec![(0.0, bpm)];
        let field = format!("floor {floor} SetSpeed");
        let mut speeds: Vec<(f64, usize, &Value)> = Vec::new();
        for (i, action) in actions.iter().enumerate() {
            if action.get("event_type").and_then(Value::as_str) == Some("SetSpeed") {
                let angle = match action.get("angle_offset") {
                    None => 0.0,
                    Some(v) => check_number(v, &format!("{field}.angle_offset"), Some(0.0))?,
                };
                speeds.push((angle, i, *action));
            }
        }
        speeds.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));

        for (angle, _, action) in speeds {
            if angle > turn {
                return Err(format!("{field}.angle_offset exceeds the outgoing arc"));
            }
            let speed_type = action
                .get("speed_type")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("{field} missing speed_type"))?;
            match speed_type {
                "bpm" => {
                    let v = action
                        .get("beats_per_minute")
                        .ok_or_else(|| format!("{field} missing beats_per_minute"))?;
                    bpm = check_number(v, &format!("{field}.beats_per_minute"), Some(0.0))?;
                }
                "multiplier" => {
                    let v = action
                        .get("bpm_multiplier")
                        .ok_or_else(|| format!("{field} missing bpm_multiplier"))?;
                    bpm *= check_number(v, &format!("{field}.bpm_multiplier"), Some(0.0))?;
                }
                _ => return Err(format!("{field}.speed_type must be bpm or multiplier")),
            }
            if !(0.0 < bpm * 3.0 && (bpm * 3.0).is_finite()) || (60.0 / bpm).is_infinite() {
                return Err(format!("{field} BPM must be positive and finite"));
            }
            if angle == changes.last().unwrap().0 {
                *changes.last_mut().unwrap() = (angle, bpm);
            } else {
                changes.push((angle, bpm));
            }
        }
        Ok(changes)
    }

    pub fn audio_entry_time(&self, step: usize) -> f64 {
        if step == self.first_step {
            0.0
        } else {
            self.arcs[step].start.max(0.0)
        }
    }

    fn generated_music(&self) -> Vec<(usize, f64, String)> {
        let mut steps: BTreeSet<usize> = self.checkpoints.clone();
        steps.insert(self.first_step);
        steps
            .into_iter()
            .map(|step| {
                (
                    step,
                    self.audio_entry_time(step),
                    format!("{CHART_SOUND_PREFIX}{}.{step}", self.id),
                )
            })
            .collect()
    }

    pub fn resume_music_start(&self, first_step: usize, music_start: f64) -> f64 {
        if first_step == self.first_step || self.count_in == 0 {
            return music_start;
        }
        let arc = &self.arcs[first_step];
        music_start.min((arc.motion_start - (self.count_in as f64) * arc.initial_beat).max(0.0))
    }

    pub fn song_origin(&self, first_step: usize) -> f64 {
        let arc = &self.arcs[first_step];
        let opening = arc.target - (self.count_in as f64) * arc.initial_beat;
        let start = self
            .music
            .iter()
            .find(|(step, _, _)| *step == first_step)
            .map(|(_, at, _)| *at)
            .unwrap_or(0.0);
        let start = self.resume_music_start(first_step, start);
        let mut minimum = opening.min(start);
        for cue in self.count_in_cues(first_step) {
            minimum = minimum.min(cue);
        }
        minimum
    }

    pub fn count_in_cues(&self, first_step: usize) -> Vec<f64> {
        let first = &self.arcs[first_step];
        let opening = first.target - (self.count_in as f64) * first.initial_beat;
        let mut cues = Vec::new();
        if self.separate_countdown_time || first_step != self.first_step {
            for i in 0..self.count_in {
                cues.push(opening + (i as f64) * first.initial_beat);
            }
        }
        for arc in &self.arcs[first_step..] {
            let wait = arc.motion_start - arc.start;
            let raw_ticks = ((wait / arc.initial_beat) * 1e8).round_ties_even() / 1e8;
            let ticks = arc.countdown.min(raw_ticks as i64);
            for i in (1..=ticks).rev() {
                cues.push(arc.motion_start - (i as f64) * arc.initial_beat);
            }
        }
        cues.sort_by(|a, b| a.total_cmp(b));
        cues.dedup();
        cues
    }
}

pub fn floor_beat(arc: &Arc) -> f64 {
    let turn = arc.sweep.abs();
    if turn == 0.0 || arc.speed_parts.len() == 1 {
        return arc.initial_beat;
    }
    for &(at, angle, speed) in arc.speed_parts.iter().rev() {
        if angle < turn {
            return (at - arc.motion_start + (turn - angle) / speed) * (180.0 / turn);
        }
    }
    arc.initial_beat
}

pub fn floor_entries(chart: &Chart) -> Vec<f64> {
    let mut entries = Vec::with_capacity(chart.arcs.len() + 1);
    entries.push(chart.arcs[0].target - (chart.count_in as f64) * chart.arcs[0].initial_beat);
    for arc in &chart.arcs[1..] {
        entries.push(arc.start);
    }
    entries.push(chart.arcs.last().unwrap().target);
    entries
}

pub fn floor_entry_beats(chart: &Chart, beats: &[f64]) -> Vec<f64> {
    let mut entry_beats = Vec::with_capacity(chart.arcs.len() + 1);
    entry_beats.push(-1.0);
    entry_beats.push(0.0);
    for (arc, &beat) in chart.arcs[1..].iter().zip(&beats[1..]) {
        let prev = *entry_beats.last().unwrap();
        entry_beats.push(prev + arc.sweep.abs() / 180.0 + (arc.motion_start - arc.start) / beat);
    }
    entry_beats
}

fn repeat_placements(
    action: &Value,
    repeats: &HashMap<usize, HashMap<String, &Value>>,
    entry_beats: &[f64],
) -> Result<Vec<(usize, f64)>, String> {
    let floor = action.get("floor").and_then(Value::as_u64).unwrap_or(0) as usize;
    let tagged = repeats.get(&floor);
    let event_tag = action
        .get("event_tag")
        .and_then(Value::as_str)
        .unwrap_or("");
    let repeat = tagged.and_then(|map| {
        event_tag
            .split_whitespace()
            .find_map(|tag| map.get(tag).copied())
    });

    let mut count = 0i64;
    let mut interval = 0.0;
    let mut gap = 1i64;
    let mut execute_here = false;
    if let Some(rep) = repeat {
        let rtype = rep
            .get("repeat_type")
            .ok_or("RepeatEvents missing repeat_type")?;
        let by_beat = check_choice(rtype, &["Beat", "Floor"], "RepeatEvents.repeat_type")? == "Beat";
        let count_key = if by_beat { "repetitions" } else { "floor_count" };
        let count_val = rep
            .get(count_key)
            .ok_or_else(|| format!("RepeatEvents missing {count_key}"))?;
        count = check_integer(count_val, "RepeatEvents.count", 0, None)?;
        if by_beat {
            let iv = rep
                .get("interval")
                .ok_or("RepeatEvents missing interval")?;
            interval = check_number(iv, "RepeatEvents.interval", Some(0.0))?;
        }
        if let Some(g) = rep.get("gap_length") {
            gap = check_integer(g, "RepeatEvents.gap_length", 0, None)?;
        }
        if let Some(eh) = rep.get("execute_on_current_floor") {
            execute_here = check_bool(eh, "RepeatEvents.execute_on_current_floor")?;
        }
    }

    let mut out = Vec::new();
    for index in 0..=count {
        let target = if interval != 0.0 {
            floor
        } else {
            floor + (index * gap) as usize
        };
        if target >= entry_beats.len() {
            break;
        }
        let offset = if interval != 0.0 {
            interval * (index as f64)
        } else if execute_here {
            0.0
        } else {
            entry_beats[target] - entry_beats[floor]
        };
        out.push((if execute_here { target } else { floor }, offset * 180.0));
    }
    Ok(out)
}

fn condition_tags(action: &Value) -> Vec<String> {
    CONDITIONS
        .iter()
        .map(|fields| {
            fields
                .iter()
                .find_map(|&key| {
                    action
                        .get(key)
                        .and_then(Value::as_str)
                        .filter(|s| !EMPTY_TAGS.contains(s))
                        .map(str::to_owned)
                })
                .unwrap_or_default()
        })
        .collect()
}

/// 等价 `CameraTrack(chart)` 校验镜头配置与全部镜头动作的合法性。
pub fn validate_camera_track(chart: &Chart) -> Result<(), String> {
    let settings = &chart.camera_settings;
    let move_to_player = match settings.get("player_rotation_and_shake") {
        None => true,
        Some(v) => check_bool(v, "settings.player_rotation_and_shake")?,
    };
    let pulse_to_player = match settings.get("player_pulse_on_floor") {
        None => true,
        Some(v) => check_bool(v, "settings.player_pulse_on_floor")?,
    };
    let movement_target = if move_to_player { "Player" } else { "Arcade" };
    if let Some(v) = settings.get("camera_rotation_target") {
        check_choice(v, CAMERA_TARGETS, "settings.camera_rotation_target")?;
    } else {
        let _ = movement_target;
    }
    if let Some(v) = settings.get("camera_shake_target") {
        check_choice(v, CAMERA_TARGETS, "settings.camera_shake_target")?;
    }
    if let Some(v) = settings.get("camera_pulse_target") {
        check_choice(v, CAMERA_TARGETS, "settings.camera_pulse_target")?;
    } else {
        let _ = pulse_to_player;
    }
    if let Some(v) = settings.get("pulse_on_floor") {
        check_bool(v, "settings.pulse_on_floor")?;
    }
    let size = match settings.get("camera_size") {
        None => 5.0,
        Some(v) => check_number(v, "settings.camera_size", Some(0.0))?,
    };
    if size == 0.0 {
        return Err("settings.camera_size must be positive".into());
    }
    if let Some(v) = settings.get("pulse_magnitude") {
        check_number(v, "settings.pulse_magnitude", Some(0.0))?;
    }
    if let Some(v) = settings.get("follow_speed_changes") {
        check_bool(v, "settings.follow_speed_changes")?;
    }
    if let Some(v) = settings.get("legacy_cam_relative_to") {
        check_bool(v, "settings.legacy_cam_relative_to")?;
    }
    if let Some(v) = settings.get("tile_shape") {
        check_choice(v, &["Long"], "settings.tile_shape")?;
    }
    if let Some(v) = settings.get("relative_to") {
        check_choice(v, REFERENCES, "settings.relative_to")?;
    }
    if let Some(v) = settings.get("position") {
        check_vector(v, "settings.position")?;
    }
    if let Some(v) = settings.get("rotation") {
        check_number(v, "settings.rotation", None)?;
    }
    if let Some(v) = settings.get("zoom") {
        check_number(v, "settings.zoom", Some(0.0))?;
    }
    if let Some(v) = settings.get("start_cam_low_vfx") {
        check_bool(v, "settings.start_cam_low_vfx")?;
    }

    let beats: Vec<f64> = chart
        .arcs
        .iter()
        .map(floor_beat)
        .chain(std::iter::once(chart.arcs.last().unwrap().beat))
        .collect();
    let entries = floor_entries(chart);
    let entry_beats = floor_entry_beats(chart, &beats);

    let mut repeats: HashMap<usize, HashMap<String, &Value>> = HashMap::new();
    let mut conditions: HashMap<usize, Vec<String>> = HashMap::new();
    for action in &chart.camera_actions {
        let kind = action.get("event_type").and_then(Value::as_str).unwrap_or("");
        let floor = action.get("floor").and_then(Value::as_u64).unwrap_or(0) as usize;
        if kind == "RepeatEvents" {
            let tag = action
                .get("tag")
                .and_then(Value::as_str)
                .ok_or("RepeatEvents missing tag")?;
            let map = repeats.entry(floor).or_default();
            for t in tag.split_whitespace() {
                map.insert(t.to_owned(), action);
            }
        } else if kind == "SetConditionalEvents" {
            conditions.insert(floor, condition_tags(action));
        }
    }

    for action in &chart.camera_actions {
        let kind = action.get("event_type").and_then(Value::as_str).unwrap_or("");
        let floor = action.get("floor").and_then(Value::as_u64).unwrap_or(0) as usize;
        let field = format!("floor {floor} {kind}.");
        if kind == "SetInputEvent" {
            validate_camera_cue(action, floor, 0.0, &beats, &entries)?;
            let target = action
                .get("target")
                .ok_or_else(|| format!("{field}target missing"))?;
            check_choice(target, INPUT_TARGETS, "SetInputEvent.target")?;
            let state = action
                .get("state")
                .ok_or_else(|| format!("{field}state missing"))?;
            check_choice(state, INPUT_STATES, "SetInputEvent.state")?;
            if let Some(v) = action.get("ignore_input") {
                check_bool(v, "SetInputEvent.ignore_input")?;
            }
            if action
                .get("target_event_tag")
                .and_then(Value::as_str)
                .is_none()
            {
                return Err("SetInputEvent missing target_event_tag".into());
            }
        } else if HIT_MOVEMENT_TYPES.contains(&kind) {
            validate_camera_cue(action, floor, 0.0, &beats, &entries)?;
        } else if kind == "RotateCamera" {
            let rot = action
                .get("rotation")
                .ok_or("RotateCamera missing rotation")?;
            check_number(rot, "RotateCamera.rotation", None)?;
        } else if MOVEMENT_TYPES.contains(&kind) {
            for (target_floor, offset) in repeat_placements(action, &repeats, &entry_beats)? {
                validate_camera_cue(action, target_floor, offset, &beats, &entries)?;
            }
            let _ = &conditions;
        }
    }
    Ok(())
}

fn validate_camera_cue(
    action: &Value,
    floor: usize,
    extra_angle: f64,
    beats: &[f64],
    entries: &[f64],
) -> Result<(), String> {
    let kind = action.get("event_type").and_then(Value::as_str).unwrap_or("");
    let field = format!("floor {floor} {kind}.");
    let angle = match action.get("angle_offset") {
        None => 0.0,
        Some(v) => check_number(v, &format!("{field}angle_offset"), None)?,
    } + extra_angle;
    let duration = match action.get("duration") {
        None => 1.0,
        Some(v) => check_number(v, &format!("{field}duration"), Some(0.0))?,
    };
    if let Some(v) = action.get("ease") {
        check_choice(v, &EASE_NAMES, &format!("{field}ease"))?;
    }
    match kind {
        "MoveCamera" => {
            if let Some(v) = action.get("position") {
                check_vector(v, &format!("{field}position"))?;
            }
            if let Some(v) = action.get("relative_to") {
                check_choice(v, REFERENCES, &format!("{field}relative_to"))?;
            }
            if let Some(v) = action.get("rotation") {
                check_number(v, &format!("{field}rotation"), None)?;
            }
            if let Some(v) = action.get("zoom") {
                check_number(v, &format!("{field}zoom"), Some(0.0))?;
            }
            for key in ["player_roll", "player_fov_offset"] {
                if let Some(v) = action.get(key) {
                    check_number(v, &format!("{field}{key}"), None)?;
                }
            }
            for key in ["dont_disable", "min_vfx_only"] {
                if let Some(v) = action.get(key) {
                    check_bool(v, &format!("{field}{key}"))?;
                }
            }
        }
        "ShakeScreen" => {
            if let Some(v) = action.get("player_strength") {
                check_number(v, &format!("{field}player_strength"), Some(0.0))?;
            }
            if let Some(v) = action.get("strength") {
                check_number(v, &format!("{field}strength"), Some(0.0))?;
            }
            if let Some(v) = action.get("intensity") {
                check_number(v, &format!("{field}intensity"), Some(0.0))?;
            }
            if let Some(v) = action.get("fade_out") {
                check_bool(v, &format!("{field}fade_out"))?;
            }
        }
        "JerkCamera" => {
            let size = action
                .get("size")
                .ok_or_else(|| format!("{field}size missing"))?;
            check_number(size, &format!("{field}size"), Some(0.3))?;
            let skew = action
                .get("should_skew_angle")
                .ok_or_else(|| format!("{field}should_skew_angle missing"))?;
            check_bool(skew, &format!("{field}should_skew_angle"))?;
        }
        "SetCameraPulse" => {
            let mag = action
                .get("magnitude")
                .ok_or_else(|| format!("{field}magnitude missing"))?;
            check_number(mag, &format!("{field}magnitude"), Some(0.0))?;
        }
        _ => {}
    }
    let beat = beats[floor];
    let _at = entries[floor] + angle * beat / 180.0;
    let _dur = duration * beat;
    Ok(())
}

#[derive(Clone, Debug)]
pub struct Tween {
    pub at: f64,
    pub end: f64,
    pub initial: f64,
    pub target: f64,
    pub ease: String,
}

#[derive(Clone, Debug)]
pub struct TileEffects {
    pub color: Option<[i64; 4]>,
    pub appear: usize,
    pub disappear: usize,
    pub arrival: [f64; 2],
    pub departure: [f64; 2],
    pub bridge_visible: bool,
    pub target: [f64; 2],
    pub spin: f64,
    pub tracks: BTreeMap<String, Vec<Tween>>,
}

impl Default for TileEffects {
    fn default() -> Self {
        Self {
            color: None,
            appear: 0,
            disappear: 0,
            arrival: [0.0, 0.0],
            departure: [0.0, 0.0],
            bridge_visible: true,
            target: [0.0, 0.0],
            spin: 0.0,
            tracks: BTreeMap::new(),
        }
    }
}

pub fn tile_index(reference: &Value, floor: usize, last: usize) -> Result<usize, String> {
    let arr = reference
        .as_array()
        .filter(|a| a.len() == 2)
        .ok_or("track tile reference must be a 2-item array")?;
    let offset = check_integer(&arr[0], "track tile offset", -(1 << 31), Some((1 << 31) - 1))?;
    let kind = arr[1]
        .as_str()
        .ok_or("track tile reference kind must be a string")?;
    let origin: i64 = match kind {
        "ThisTile" => floor as i64,
        "Start" => 0,
        "End" => last as i64,
        other => return Err(format!("invalid tile reference kind: {other}")),
    };
    Ok((origin + offset).clamp(0, last as i64) as usize)
}

pub(crate) fn track_range(
    action: &Value,
    floor: usize,
    last: usize,
) -> Result<(std::ops::RangeInclusive<usize>, usize), String> {
    let kind = action.get("event_type").and_then(Value::as_str).unwrap_or("");
    let resolve = |key| {
        action.get(key).map_or(Ok(floor.min(last)), |reference| {
            tile_index(reference, floor, last)
        })
    };
    let start = resolve("start_tile")?;
    let end = resolve("end_tile")?;
    let (low, high) = if start <= end {
        (start, end)
    } else {
        (end, start)
    };
    let gap = match action.get("gap_length") {
        None => 0usize,
        Some(v) => check_integer(v, &format!("{kind}.gap_length"), 0, None)? as usize,
    };
    Ok((low..=high, gap + 1))
}

fn timed_range(
    action: &Value,
    entries: &[f64],
    beats: &[f64],
    last: usize,
) -> Result<(f64, f64, Vec<usize>), String> {
    let kind = action.get("event_type").and_then(Value::as_str).unwrap_or("");
    let floor = action.get("floor").and_then(Value::as_u64).unwrap_or(0) as usize;
    let (range, stride) = track_range(action, floor, last)?;
    let beat = beats[floor];
    let angle_offset = match action.get("angle_offset") {
        None => 0.0,
        Some(v) => check_number(v, &format!("{kind}.angle_offset"), None)?,
    };
    let at = entries[floor] + angle_offset * beat / 180.0;
    let duration = match action.get("duration") {
        None => 1.0,
        Some(v) => check_number(v, &format!("{kind}.duration"), Some(0.0))?,
    } * beat;
    Ok((at, duration, range.step_by(stride).collect()))
}

pub fn parse_rgba(color: &Value, field: &str) -> Result<[i64; 4], String> {
    let s = color
        .as_str()
        .ok_or_else(|| format!("{field} must be RRGGBB or RRGGBBAA"))?;
    let hex = s.strip_prefix('#').unwrap_or(s);
    if !(hex.len() == 6 || hex.len() == 8) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("{field} must be RRGGBB or RRGGBBAA"));
    }
    let r = i64::from_str_radix(&hex[0..2], 16).unwrap();
    let g = i64::from_str_radix(&hex[2..4], 16).unwrap();
    let b = i64::from_str_radix(&hex[4..6], 16).unwrap();
    let a = if hex.len() == 8 {
        i64::from_str_radix(&hex[6..8], 16).unwrap()
    } else {
        255
    };
    Ok([r, g, b, a])
}

#[derive(Clone, Debug)]
struct AppearanceRules {
    color: Option<[i64; 4]>,
    track_animation: usize,
    track_disappear_animation: usize,
    beats_ahead: f64,
    beats_behind: f64,
}

impl Default for AppearanceRules {
    fn default() -> Self {
        Self {
            color: None,
            track_animation: 0,
            track_disappear_animation: 0,
            beats_ahead: 3.0,
            beats_behind: 4.0,
        }
    }
}

fn apply_appearance(rules: &mut AppearanceRules, action: &Value) -> Result<(), String> {
    if let Some(v) = action.get("track_color_type") {
        check_choice(v, &["Single"], "track_color_type")?;
    }
    if let Some(color) = action.get("track_color") {
        rules.color = if color.is_null() {
            None
        } else {
            Some(parse_rgba(color, "track_color")?)
        };
    }
    if let Some(v) = action.get("track_animation") {
        let s = v
            .as_str()
            .ok_or_else(|| format!("track_animation is invalid: {v}"))?;
        rules.track_animation = APPEAR_TYPES
            .iter()
            .position(|&name| name == s)
            .ok_or_else(|| format!("track_animation is invalid: {v}"))?;
    }
    if let Some(v) = action.get("track_disappear_animation") {
        let s = v
            .as_str()
            .ok_or_else(|| format!("track_disappear_animation is invalid: {v}"))?;
        rules.track_disappear_animation = DISAPPEAR_TYPES
            .iter()
            .position(|&name| name == s)
            .ok_or_else(|| format!("track_disappear_animation is invalid: {v}"))?;
    }
    if let Some(v) = action.get("beats_ahead") {
        rules.beats_ahead = check_number(v, "beats_ahead", Some(0.0))?;
    }
    if let Some(v) = action.get("beats_behind") {
        rules.beats_behind = check_number(v, "beats_behind", Some(0.0))?;
    }
    Ok(())
}

fn apply_bridge(
    effect: &mut TileEffects,
    at: f64,
    duration: f64,
    turn_off: bool,
    brightness: f64,
    color: [i64; 3],
) {
    let target = if turn_off { 0.0 } else { 1.0 };
    if !effect.tracks.contains_key("bridge") {
        effect.bridge_visible = turn_off;
        effect.tracks.insert("bridge".to_owned(), Vec::new());
    }
    let visibility = effect.tracks.get_mut("bridge").unwrap();
    let mut initial = if effect.bridge_visible { 1.0 } else { 0.0 };
    for previous in visibility.iter().rev() {
        if at >= previous.at {
            let fraction = if at < previous.end {
                (at - previous.at) / (previous.end - previous.at)
            } else {
                1.0
            };
            initial = previous.initial + (previous.target - previous.initial) * fraction;
            break;
        }
    }
    while visibility.last().is_some_and(|t| t.at >= at) {
        visibility.pop();
    }
    let steps = if duration != 0.0 {
        BRIDGE_FLASH_STEPS
    } else {
        1
    };
    for index in 0..steps {
        let (src, dst) = if index % 2 == 0 {
            (initial, target)
        } else {
            (target, initial)
        };
        let start = at + duration * (index as f64) / (steps as f64);
        let end = at + duration * ((index + 1) as f64) / (steps as f64);
        visibility.push(Tween {
            at: start,
            end,
            initial: src,
            target: dst,
            ease: "Linear".to_owned(),
        });
    }

    if color != [255, 255, 255] || effect.tracks.contains_key("flash_r") {
        for (&channel, component) in FLASH_COLOR_CHANNELS.iter().zip(color) {
            let value = (component as f64) / 255.0;
            effect
                .tracks
                .entry(channel.to_owned())
                .or_default()
                .push(Tween {
                    at,
                    end: at,
                    initial: value,
                    target: value,
                    ease: "Linear".to_owned(),
                });
        }
    }
    let flash = effect.tracks.entry("flash".to_owned()).or_default();
    while flash.last().is_some_and(|t| t.at >= at) {
        flash.pop();
    }
    if duration != 0.0 && brightness != 0.0 {
        for pulse in 0..3 {
            let start = at + duration * (pulse as f64) / 3.0;
            flash.push(Tween {
                at: start,
                end: start + duration / 6.0,
                initial: brightness,
                target: 0.0,
                ease: "Linear".to_owned(),
            });
        }
    } else {
        flash.push(Tween {
            at,
            end: at,
            initial: 0.0,
            target: 0.0,
            ease: "Linear".to_owned(),
        });
    }
}

pub fn compile_effects(
    chart: &Chart,
    poses: &[[f64; 6]],
    entries: &[f64],
    beats: &[f64],
) -> Result<BTreeMap<usize, TileEffects>, String> {
    let mut appearances: HashMap<usize, Vec<&Value>> = HashMap::new();
    let mut timed: Vec<((f64, f64, Vec<usize>), &Value)> = Vec::new();
    for action in &chart.track_actions {
        let kind = action.get("event_type").and_then(Value::as_str).unwrap_or("");
        if TRACK_APPEARANCE_TYPES.contains(&kind) {
            let floor = action.get("floor").and_then(Value::as_u64).unwrap_or(0) as usize;
            appearances.entry(floor).or_default().push(action);
        } else if kind == "LightBridge" || kind == "CollectTrack" {
            let range = timed_range(action, entries, beats, chart.length)?;
            timed.push((range, action));
        }
    }

    let mut effects: BTreeMap<usize, TileEffects> = BTreeMap::new();
    if !appearances.is_empty() {
        let mut rules = AppearanceRules::default();
        let last = poses.len() - 1;
        for tile in 0..poses.len() {
            let mut local = rules.clone();
            if let Some(list) = appearances.get(&tile) {
                for action in list {
                    apply_appearance(&mut local, action)?;
                    let single = match action.get("just_this_tile") {
                        None => false,
                        Some(v) => check_bool(v, "just_this_tile")?,
                    };
                    if !single {
                        apply_appearance(&mut rules, action)?;
                    }
                }
            }
            let color = local.color;
            let appear = local.track_animation;
            let disappear = if tile < last {
                local.track_disappear_animation
            } else {
                0
            };
            if color.is_none() && appear == 0 && disappear == 0 {
                continue;
            }
            let effect = effects.entry(tile).or_default();
            effect.color = color;
            effect.appear = appear;
            effect.disappear = disappear;
            let beat = beats[tile];
            let duration = (beat * 0.5).min(0.5);
            if appear != 0 {
                let at = (entries[tile] - local.beats_ahead * beat).max(0.0);
                effect.tracks.insert(
                    "appear".to_owned(),
                    vec![Tween {
                        at,
                        end: at + duration,
                        initial: 0.0,
                        target: 1.0,
                        ease: if appear == 1 { "Linear" } else { "OutSine" }.to_owned(),
                    }],
                );
                if appear == 2 && tile > 0 {
                    effect.arrival = [
                        poses[tile - 1][0] - poses[tile][0],
                        poses[tile - 1][1] - poses[tile][1],
                    ];
                }
            }
            if disappear != 0 {
                let at = entries[tile + 1] + local.beats_behind * beat;
                effect.tracks.insert(
                    "disappear".to_owned(),
                    vec![Tween {
                        at,
                        end: at + duration,
                        initial: 0.0,
                        target: 1.0,
                        ease: if disappear == 1 { "Linear" } else { "OutSine" }.to_owned(),
                    }],
                );
                if disappear == 2 {
                    effect.departure = [
                        poses[tile + 1][0] - poses[tile][0],
                        poses[tile + 1][1] - poses[tile][1],
                    ];
                }
            }
        }
    }

    timed.sort_by(|a, b| a.0.0.total_cmp(&b.0.0));
    for ((at, duration, tiles), action) in timed {
        let kind = action.get("event_type").and_then(Value::as_str).unwrap_or("");
        if kind == "LightBridge" {
            let turn_off = match action.get("turn_off") {
                None => false,
                Some(v) => check_bool(v, "LightBridge.turn_off")?,
            };
            let mut brightness = match action.get("brightness") {
                None => 0.5,
                Some(v) => check_number(v, "LightBridge.brightness", Some(0.0))?,
            };
            if brightness > 1.0 {
                return Err("LightBridge.brightness must be at most 1".into());
            }
            let default_color = Value::String("ffffff".to_owned());
            let color = parse_rgba(
                action.get("color").unwrap_or(&default_color),
                "LightBridge.color",
            )?;
            brightness *= (color[3] as f64) / 255.0;
            for tile in tiles {
                apply_bridge(
                    effects.entry(tile).or_default(),
                    at,
                    duration,
                    turn_off,
                    brightness,
                    [color[0], color[1], color[2]],
                );
            }
        } else {
            let tp = action
                .get("target_position")
                .ok_or("CollectTrack missing target_position")?;
            let (tx_opt, ty_opt) = check_vector(tp, "CollectTrack.target_position")?;
            let (Some(mut tx), Some(mut ty)) = (tx_opt, ty_opt) else {
                return Err("CollectTrack.target_position requires both coordinates".into());
            };
            if let Some(target_tile) = action.get("target_tile") {
                let floor = action.get("floor").and_then(Value::as_u64).unwrap_or(0) as usize;
                let tf = tile_index(target_tile, floor, chart.length)?;
                tx += poses[tf][0];
                ty += poses[tf][1];
            }
            let spin = match action.get("rotation") {
                None => 90.0,
                Some(v) => check_number(v, "CollectTrack.rotation", None)?,
            };
            for tile in tiles {
                let effect = effects.entry(tile).or_default();
                if !effect.tracks.contains_key("collect") {
                    effect.target = [tx, ty];
                    effect.spin = spin;
                    effect.tracks.insert(
                        "collect".to_owned(),
                        vec![Tween {
                            at,
                            end: at + duration,
                            initial: 0.0,
                            target: 1.0,
                            ease: "InCubic".to_owned(),
                        }],
                    );
                }
            }
        }
    }
    Ok(effects)
}

#[derive(Clone, Debug)]
pub struct FlashTween {
    pub at: f64,
    pub end: f64,
    pub initial: [f64; 4], // r, g, b (0..255), a (0..1)
    pub target: [f64; 4],
    pub ease: String,
}

#[derive(Clone, Debug)]
pub struct ScreenEffects {
    pub flash: [Vec<FlashTween>; 2],
    pub flash_range: Option<(f64, f64)>,
}

impl ScreenEffects {
    pub fn compile(chart: &Chart) -> Result<Self, String> {
        let entries = floor_entries(chart);
        let beats: Vec<f64> = chart
            .arcs
            .iter()
            .map(floor_beat)
            .chain(std::iter::once(chart.arcs.last().unwrap().beat))
            .collect();
        let entry_beats = floor_entry_beats(chart, &beats);

        let mut repeats: HashMap<usize, HashMap<String, &Value>> = HashMap::new();
        let mut bound: HashMap<usize, HashSet<String>> = HashMap::new();
        for action in &chart.camera_actions {
            let kind = action.get("event_type").and_then(Value::as_str).unwrap_or("");
            let floor = action.get("floor").and_then(Value::as_u64).unwrap_or(0) as usize;
            if kind == "RepeatEvents" {
                let tag = action
                    .get("tag")
                    .and_then(Value::as_str)
                    .ok_or("RepeatEvents missing tag")?;
                let map = repeats.entry(floor).or_default();
                for t in tag.split_whitespace() {
                    map.insert(t.to_owned(), action);
                }
            } else if kind == "SetConditionalEvents" {
                let set = bound.entry(floor).or_default();
                for t in condition_tags(action) {
                    set.insert(t);
                }
            } else if kind == "SetInputEvent" {
                let tag = action
                    .get("target_event_tag")
                    .and_then(Value::as_str)
                    .ok_or("SetInputEvent missing target_event_tag")?;
                bound.entry(floor).or_default().insert(tag.to_owned());
            }
        }

        let mut cues: Vec<(f64, f64, String, &Value, String)> = Vec::new();
        for action in &chart.screen_actions {
            let kind = action.get("event_type").and_then(Value::as_str).unwrap_or("");
            let orig_floor = action.get("floor").and_then(Value::as_u64).unwrap_or(0) as usize;
            let field = format!("floor {orig_floor} {kind}.");
            let tag = action
                .get("event_tag")
                .and_then(Value::as_str)
                .unwrap_or("");
            if !tag.is_empty()
                && let Some(b) = bound.get(&orig_floor)
                && (b.contains(tag) || tag.split_whitespace().any(|t| b.contains(t)))
            {
                return Err(format!(
                    "{field}event_tag must refer to a timed screen effect"
                ));
            }
            let angle = match action.get("angle_offset") {
                None => 0.0,
                Some(v) => check_number(v, &format!("{field}angle_offset"), None)?,
            };
            let default_dur = if kind == "Flash" { 1.0 } else { 0.0 };
            let duration = match action.get("duration") {
                None => default_dur,
                Some(v) => check_number(v, &format!("{field}duration"), Some(0.0))?,
            };
            let ease = match action.get("ease") {
                None => "Linear".to_owned(),
                Some(v) => check_choice(v, &EASE_NAMES, &format!("{field}ease"))?.to_owned(),
            };
            for (floor, offset) in repeat_placements(action, &repeats, &entry_beats)? {
                let beat = beats[floor];
                let at = entries[floor] + (angle + offset) * beat / 180.0;
                if !at.is_finite() {
                    return Err(format!("{field}time must be a finite number"));
                }
                let end = at + duration * beat;
                if !end.is_finite() {
                    return Err(format!("{field}end must be a finite number"));
                }
                cues.push((at, end, ease.clone(), action, field.clone()));
            }
        }
        cues.sort_by(|a, b| a.0.total_cmp(&b.0));

        let mut flash: [Vec<FlashTween>; 2] = [Vec::new(), Vec::new()];
        for (at, end, ease, action, field) in cues {
            let kind = action.get("event_type").and_then(Value::as_str).unwrap_or("");
            if kind == "Flash" {
                let plane = match action.get("plane") {
                    None => "Background",
                    Some(v) => check_choice(v, FLASH_PLANES, &format!("{field}plane"))?,
                };
                let default_white = Value::String("ffffff".to_owned());
                let first = parse_rgba(
                    action.get("start_color").unwrap_or(&default_white),
                    &format!("{field}start_color"),
                )?;
                let last = parse_rgba(
                    action.get("end_color").unwrap_or(&default_white),
                    &format!("{field}end_color"),
                )?;
                let start_alpha = match action.get("start_opacity") {
                    None => 100.0,
                    Some(v) => check_number(v, &format!("{field}start_opacity"), Some(0.0))?,
                }
                .min(100.0);
                let end_alpha = match action.get("end_opacity") {
                    None => 0.0,
                    Some(v) => check_number(v, &format!("{field}end_opacity"), Some(0.0))?,
                }
                .min(100.0);
                let idx = usize::from(plane == "Foreground");
                flash[idx].push(FlashTween {
                    at,
                    end,
                    initial: [
                        first[0] as f64,
                        first[1] as f64,
                        first[2] as f64,
                        start_alpha / 100.0,
                    ],
                    target: [
                        last[0] as f64,
                        last[1] as f64,
                        last[2] as f64,
                        end_alpha / 100.0,
                    ],
                    ease,
                });
            } else if kind == "SetFilter" {
                let name = action
                    .get("filter")
                    .and_then(Value::as_str)
                    .unwrap_or("Grayscale");
                if !FILTERS.contains(&name) {
                    return Err(format!("{field}filter is unsupported: {name:?}"));
                }
                if let Some(v) = action.get("intensity") {
                    check_number(v, &format!("{field}intensity"), None)?;
                }
                if let Some(v) = action.get("enabled") {
                    check_bool(v, &format!("{field}enabled"))?;
                }
                if let Some(v) = action.get("disable_others") {
                    check_bool(v, &format!("{field}disable_others"))?;
                }
            } else {
                if let Some(v) = action.get("enabled") {
                    check_bool(v, &format!("{field}enabled"))?;
                }
                if let Some(v) = action.get("threshold") {
                    check_number(v, &format!("{field}threshold"), Some(0.0))?;
                }
                if let Some(v) = action.get("intensity") {
                    check_number(v, &format!("{field}intensity"), Some(0.0))?;
                }
                if let Some(v) = action.get("color") {
                    parse_rgba(v, &format!("{field}color"))?;
                }
            }
        }

        let mut flash_range = None;
        if !flash[0].is_empty() || !flash[1].is_empty() {
            let mut start = chart
                .checkpoints
                .iter()
                .copied()
                .chain(std::iter::once(chart.first_step))
                .map(|step| chart.song_origin(step))
                .fold(f64::INFINITY, f64::min);
            start = start.min(0.0);
            for layer in &flash {
                for f in layer {
                    start = start.min(f.at);
                }
            }
            let bg_end = chart
                .background
                .as_ref()
                .map_or(0.0, |(_, dur)| *dur);
            let mut end = bg_end.max(start + 1.0 / 256.0);
            for layer in &flash {
                for f in layer {
                    end = end.max(f.end);
                }
            }
            if !(end - start).is_finite() {
                return Err("Flash.clock_span must be a finite number".into());
            }
            flash_range = Some((start, end));
        }

        Ok(Self { flash, flash_range })
    }
}

pub fn song_tick(position: f64, start: f64, end: f64) -> i64 {
    let progress = ((position - start) / (end - start)).clamp(0.0, 1.0);
    ((BACKGROUND_TIME_STEPS as f64) * progress + 0.5).floor() as i64
}

pub fn direction_code(angle: f64) -> i64 {
    1 + py_round(angle * 1020.0 / 360.0).rem_euclid(1020)
}

fn positioned_floors(chart: &Chart) -> Result<(Vec<[f64; 6]>, Vec<bool>), String> {
    let mut events: HashMap<usize, Vec<&Value>> = HashMap::new();
    for action in &chart.track_actions {
        if action.get("event_type").and_then(Value::as_str) == Some("PositionTrack") {
            let editor_only = match action.get("editor_only") {
                None => false,
                Some(v) => check_bool(v, "editor_only")?,
            };
            if !editor_only {
                let floor = action.get("floor").and_then(Value::as_u64).unwrap_or(0) as usize;
                events.entry(floor).or_default().push(action);
            }
        }
    }

    let mut positions = chart.tiles.clone();
    let initial_stick = match chart.track_settings.get("stick_to_floors") {
        None => true,
        Some(v) => check_bool(v, "stick_to_floors")?,
    };
    let mut persistent = [
        0.0,
        0.0,
        0.0,
        1.0,
        1.0,
        if initial_stick { 1.0 } else { 0.0 },
    ];
    let mut poses = Vec::with_capacity(chart.tiles.len());
    let mut sticking = Vec::with_capacity(chart.tiles.len());

    for (floor, &(x, y)) in chart.tiles.iter().enumerate() {
        let mut local = persistent;
        if let Some(list) = events.get(&floor) {
            for action in list {
                let single = match action.get("just_this_tile") {
                    None => false,
                    Some(v) => check_bool(v, "just_this_tile")?,
                };
                if let Some(po) = action.get("position_offset") {
                    let (dx_opt, dy_opt) = check_vector(po, "PositionTrack.position_offset")?;
                    let dx = dx_opt.ok_or("PositionTrack.position_offset.x must be a finite number")?;
                    let dy = dy_opt.ok_or("PositionTrack.position_offset.y must be a finite number")?;
                    local[0] += dx;
                    local[1] += dy;
                    let default_rel =
                        Value::Array(vec![Value::from(0), Value::from("ThisTile")]);
                    let reference = tile_index(
                        action.get("relative_to").unwrap_or(&default_rel),
                        floor,
                        chart.length,
                    )?;
                    if reference != floor {
                        let (ref_x, ref_y) = positions[reference];
                        local[0] += ref_x - x - persistent[0];
                        local[1] += ref_y - y - persistent[1];
                    }
                    if !single {
                        persistent[0] = local[0];
                        persistent[1] = local[1];
                    }
                }
                for (index, name) in [(2usize, "rotation"), (3, "scale"), (4, "opacity")] {
                    if let Some(v) = action.get(name) {
                        let divisor = if index == 2 { 1.0 } else { 100.0 };
                        local[index] =
                            check_number(v, &format!("PositionTrack.{name}"), None)? / divisor;
                        if !single {
                            persistent[index] = local[index];
                        }
                    }
                }
                if let Some(v) = action.get("stick_to_floors") {
                    local[5] = if check_bool(v, "PositionTrack.stick_to_floors")? {
                        1.0
                    } else {
                        0.0
                    };
                    if !single {
                        persistent[5] = local[5];
                    }
                }
            }
        }
        let [dx, dy, rotation, scale, opacity, stick] = local;
        positions[floor] = (x + dx, y + dy);
        poses.push([x + dx, y + dy, rotation, scale, scale, opacity]);
        sticking.push(stick != 0.0);
    }
    Ok((poses, sticking))
}

struct MoveData {
    at: f64,
    floor: usize,
    duration: f64,
    ease: String,
    tiles: Vec<usize>,
    targets: [Option<f64>; 6],
}

fn parse_movement(
    action: &Value,
    entries: &[f64],
    beats: &[f64],
    last: usize,
) -> Result<MoveData, String> {
    let (at, duration, tiles) = timed_range(action, entries, beats, last)?;
    let ease = match action.get("ease") {
        None => "Linear".to_owned(),
        Some(v) => check_choice(v, &EASE_NAMES, "MoveTrack.ease")?.to_owned(),
    };
    let (dx, dy) = if let Some(v) = action.get("position_offset") {
        check_vector(v, "MoveTrack.position_offset")?
    } else {
        (None, None)
    };
    let (sx, sy) = if let Some(v) = action.get("scale") {
        check_vector(v, "MoveTrack.scale")?
    } else {
        (None, None)
    };
    let rotation = match action.get("rotation_offset") {
        None => None,
        Some(v) => Some(check_number(v, "MoveTrack.rotation_offset", None)?),
    };
    let opacity = match action.get("opacity") {
        None => None,
        Some(v) => Some(check_number(v, "MoveTrack.opacity", None)? / 100.0),
    };
    let floor = action.get("floor").and_then(Value::as_u64).unwrap_or(0) as usize;
    Ok(MoveData {
        at,
        floor,
        duration,
        ease,
        tiles,
        targets: [
            dx,
            dy,
            rotation,
            sx.map(|v| v / 100.0),
            sy.map(|v| v / 100.0),
            opacity,
        ],
    })
}

fn build_timelines(poses: &[[f64; 6]], moves: &[&MoveData]) -> Vec<Vec<(usize, Vec<Tween>)>> {
    let mut tracks: Vec<Vec<(usize, Vec<Tween>)>> = vec![Vec::new(); poses.len()];
    let mut sorted = moves.to_vec();
    sorted.sort_by(|a, b| a.at.total_cmp(&b.at).then(a.floor.cmp(&b.floor)));
    for mv in sorted {
        for &tile in &mv.tiles {
            for (channel, opt_target) in mv.targets.iter().enumerate() {
                let Some(mut target) = *opt_target else {
                    continue;
                };
                let tile_tracks = &mut tracks[tile];
                let track = if let Some(pos) = tile_tracks.iter().position(|(ch, _)| *ch == channel)
                {
                    &mut tile_tracks[pos].1
                } else {
                    tile_tracks.push((channel, Vec::new()));
                    &mut tile_tracks.last_mut().unwrap().1
                };
                if channel < 2 {
                    target += poses[tile][channel];
                }
                let initial = track.last().map_or(poses[tile][channel], |t| t.target);
                if track.last().is_some_and(|t| t.at == mv.at) {
                    track.pop();
                }
                track.push(Tween {
                    at: mv.at,
                    end: mv.at + mv.duration,
                    initial,
                    target,
                    ease: mv.ease.clone(),
                });
            }
        }
    }
    tracks
}

#[derive(Clone, Debug)]
pub struct TrackLayout {
    pub half_width: f64,
    pub poses: Vec<[f64; 6]>,
    pub judgment_floors: Vec<usize>,
    pub judgment_ranks: BTreeMap<usize, usize>,
    pub screen_effects: Option<ScreenEffects>,
    pub effects: BTreeMap<usize, TileEffects>,
    pub variants: Vec<Vec<Vec<(usize, Vec<Tween>)>>>,
}

impl TrackLayout {
    pub fn compile(chart: &Chart) -> Result<Self, String> {
        let shape = chart
            .track_settings
            .get("tile_shape")
            .cloned()
            .unwrap_or_else(|| Value::String("Long".to_owned()));
        check_choice(&shape, &["Long"], "settings.tile_shape")?;
        let (poses, _) = positioned_floors(chart)?;
        let mut judgment_floors: Vec<usize> = chart
            .arcs
            .iter()
            .enumerate()
            .filter_map(|(step, arc)| (!arc.auto).then_some(step))
            .collect();
        judgment_floors.push(chart.length);
        let judgment_ranks: BTreeMap<usize, usize> = judgment_floors
            .iter()
            .enumerate()
            .map(|(rank, &floor)| (floor, rank))
            .collect();
        let entries = floor_entries(chart);
        let screen_effects = if chart.screen_actions.is_empty() {
            None
        } else {
            Some(ScreenEffects::compile(chart)?)
        };
        let beats: Vec<f64> = chart
            .arcs
            .iter()
            .map(floor_beat)
            .chain(std::iter::once(chart.arcs.last().unwrap().beat))
            .collect();
        let effects = compile_effects(chart, &poses, &entries, &beats)?;

        let mut recovery_tags: HashMap<usize, String> = HashMap::new();
        for action in &chart.camera_actions {
            if action.get("event_type").and_then(Value::as_str) == Some("SetConditionalEvents") {
                let floor = action.get("floor").and_then(Value::as_u64).unwrap_or(0) as usize;
                if let Some(tag) = action.get("on_checkpoint_tag").and_then(Value::as_str) {
                    recovery_tags.insert(floor, tag.to_owned());
                }
            }
        }

        let mut automatic = Vec::new();
        let mut resets: BTreeMap<usize, Vec<MoveData>> = BTreeMap::new();
        for action in &chart.track_actions {
            if action.get("event_type").and_then(Value::as_str) != Some("MoveTrack") {
                continue;
            }
            if let Some(v) = action.get("max_vfx_only") {
                check_bool(v, "MoveTrack.max_vfx_only")?;
            }
            let mv = parse_movement(action, &entries, &beats, chart.length)?;
            let tag = action
                .get("event_tag")
                .and_then(Value::as_str)
                .unwrap_or("");
            let floor = action.get("floor").and_then(Value::as_u64).unwrap_or(0) as usize;
            if tag.is_empty() {
                automatic.push(mv);
            } else if recovery_tags.get(&floor).is_some_and(|t| t == tag) {
                resets.entry(floor).or_default().push(mv);
            } else {
                return Err(format!(
                    "MoveTrack on floor {floor}: bake hit-triggered actions before loading"
                ));
            }
        }

        let auto_refs: Vec<&MoveData> = automatic.iter().collect();
        let mut variants = vec![build_timelines(&poses, &auto_refs)];
        if !resets.is_empty() {
            let checkpoints: Vec<usize> = chart
                .checkpoints
                .iter()
                .copied()
                .filter(|&cp| cp != chart.first_step)
                .collect();
            if checkpoints.len() >= TRACK_WORD_BASE / TRACK_CHART_BASE {
                return Err("too many MoveTrack checkpoint variants".into());
            }
            for checkpoint in checkpoints {
                let latest = resets.keys().copied().filter(|&tile| tile <= checkpoint).max();
                if let Some(tile) = latest {
                    let mut combined = auto_refs.clone();
                    combined.extend(resets[&tile].iter());
                    variants.push(build_timelines(&poses, &combined));
                } else {
                    variants.push(variants[0].clone());
                }
            }
        }

        Ok(Self {
            half_width: TILE_HALF_WIDTH,
            poses,
            judgment_floors,
            judgment_ranks,
            screen_effects,
            effects,
            variants,
        })
    }
}

#[derive(Clone, Debug)]
pub struct StartMapLayout {
    pub map_tiles: BTreeSet<(i64, i64)>,
    pub world_tiles: BTreeMap<(i64, i64), String>,
    pub continue_tile: Option<(i64, i64)>,
    pub calibration_tile: Option<(i64, i64)>,
    pub exit_tile: Option<(i64, i64)>,
}

pub fn parse_start_map_layout(
    layout: &[String],
    world_ids: &[String],
) -> Result<StartMapLayout, String> {
    let mut positions: HashMap<char, Vec<(i64, i64)>> =
        "ox#><w".chars().map(|c| (c, Vec::new())).collect();
    for (row, tiles) in layout.iter().enumerate() {
        for (column, marker) in tiles.chars().enumerate() {
            if marker != ' ' {
                let list = positions
                    .get_mut(&marker)
                    .ok_or_else(|| format!("START_MAP_LAYOUT contains unknown marker {marker:?}"))?;
                list.push((column as i64, row as i64));
            }
        }
    }
    if positions[&'x'].len() != 1
        || ['#', '>', '<'].iter().any(|m| positions[m].len() > 1)
    {
        return Err(
            "START_MAP_LAYOUT requires one x and allows at most one #, > and <".into(),
        );
    }
    if positions[&'w'].len() > world_ids.len() {
        return Err("START_MAP_LAYOUT has more w markers than worlds".into());
    }

    let (spawn_x, spawn_row) = positions[&'x'][0];
    for list in positions.values_mut() {
        for (col, row) in list.iter_mut() {
            *col -= spawn_x;
            *row = spawn_row - *row;
        }
    }
    let map_tiles: BTreeSet<(i64, i64)> = positions.values().flatten().copied().collect();
    let world_tiles: BTreeMap<(i64, i64), String> = positions[&'w']
        .iter()
        .copied()
        .zip(world_ids.iter().cloned())
        .collect();

    Ok(StartMapLayout {
        map_tiles,
        world_tiles,
        continue_tile: positions[&'>'].first().copied(),
        calibration_tile: positions[&'#'].first().copied(),
        exit_tile: positions[&'<'].first().copied(),
    })
}
