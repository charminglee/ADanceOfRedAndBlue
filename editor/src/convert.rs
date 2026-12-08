use std::collections::{BTreeMap, HashMap, HashSet};

use serde_json::{Map, Value, json};

const SETTING_FIELDS: &[(&str, &str)] = &[
    ("artist", "artist"),
    ("offset", "offset"),
    ("countdownTicks", "countdown_ticks"),
    ("separateCountdownTime", "separate_countdown_time"),
    ("relativeTo", "relative_to"),
    ("position", "position"),
    ("rotation", "rotation"),
    ("zoom", "zoom"),
    ("playerRotationAndShake", "player_rotation_and_shake"),
    ("pulseOnFloor", "pulse_on_floor"),
    ("playerPulseOnFloor", "player_pulse_on_floor"),
    ("cameraRotationTarget", "camera_rotation_target"),
    ("cameraShakeTarget", "camera_shake_target"),
    ("cameraPulseTarget", "camera_pulse_target"),
    ("startCamLowVFX", "start_cam_low_vfx"),
    ("legacyCamRelativeTo", "legacy_cam_relative_to"),
    ("cameraSize", "camera_size"),
    ("pulseMagnitude", "pulse_magnitude"),
    ("followSpeedChanges", "follow_speed_changes"),
    ("stickToFloors", "stick_to_floors"),
];

const CONDITIONAL_EVENT_FIELDS: &[(&str, &str)] = &[
    ("perfectTag", "perfect_tag"),
    ("hitTag", "hit_tag"),
    ("earlyPerfectTag", "early_perfect_tag"),
    ("latePerfectTag", "late_perfect_tag"),
    ("barelyTag", "barely_tag"),
    ("veryEarlyTag", "very_early_tag"),
    ("veryLateTag", "very_late_tag"),
    ("missTag", "miss_tag"),
    ("tooEarlyTag", "too_early_tag"),
    ("tooLateTag", "too_late_tag"),
    ("lossTag", "loss_tag"),
    ("onCheckpointTag", "on_checkpoint_tag"),
];

const BOOL_FIELDS: &[&str] = &[
    "separate_countdown_time",
    "follow_speed_changes",
    "player_rotation_and_shake",
    "pulse_on_floor",
    "player_pulse_on_floor",
    "start_cam_low_vfx",
    "dont_disable",
    "min_vfx_only",
    "fade_out",
    "execute_on_current_floor",
    "ignore_input",
    "just_this_tile",
    "editor_only",
    "stick_to_floors",
    "max_vfx_only",
    "turn_off",
    "enabled",
    "disable_others",
];

const SCREEN_EFFECT_TYPES: &[&str] = &["Flash", "SetFilter", "Bloom"];

const FILTERS: &[&str] = &[
    // 畸变滤镜
    "Fisheye",
    "Waves",
    "LightWater",
    "Aberration",
    "Glitch",
    "MotionBlur",
    // 色彩滤镜
    "Grayscale",
    "Sepia",
    "Invert",
    "Contrast",
    "Posterize",
    "Drawing",
    "OilPaint",
    // 氛围滤镜
    "VHS",
    "Static",
    "Grain",
    "Compression",
    "EightiesTV",
    "Rain",
    "Blizzard",
    "PixelSnow",
];

const DEPENDENCIES: &[&str] = &["RepeatEvents", "SetConditionalEvents", "SetInputEvent"];

#[derive(Clone, Debug)]
pub struct ConvertedChart {
    pub data: Value,
    pub skipped: BTreeMap<String, usize>,
    pub converted: bool,
}

impl ConvertedChart {
    pub fn skipped_summary(&self) -> Option<String> {
        let total: usize = self.skipped.values().sum();
        if total == 0 {
            return None;
        }
        let details = self
            .skipped
            .iter()
            .map(|(kind, count)| format!("{kind} ×{count}"))
            .collect::<Vec<_>>()
            .join("、");
        Some(format!("已跳过 {total} 条模组不支持的动作（{details}）"))
    }
}

pub fn is_converted_chart(source: &Value) -> bool {
    source.get("angle_data").is_some()
}

/// 将导入的谱面统一转换为标准 ADRB 谱面数据；若输入已是 ADRB 格式则直接规范化返回。
pub fn convert_imported_chart(
    source: &Value,
    stem_hint: Option<&str>,
) -> Result<ConvertedChart, String> {
    if is_converted_chart(source) {
        let object = source.as_object().ok_or("谱面根节点必须为 JSON 对象")?;
        let angles = object
            .get("angle_data")
            .and_then(Value::as_array)
            .ok_or("谱面缺少有效的 angle_data 数组")?;
        let mut settings = object
            .get("settings")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        settings.entry("bpm").or_insert_with(|| json!(120.0));
        settings.entry("song_filename").or_insert_with(|| json!(""));
        settings.entry("tile_shape").or_insert_with(|| json!("Long"));
        normalize_bool_fields(&mut settings);

        let mut actions = object
            .get("actions")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for action in &mut actions {
            if let Some(map) = action.as_object_mut() {
                normalize_bool_fields(map);
            }
        }

        let mut normalized = Map::new();
        normalized.insert("angle_data".into(), Value::Array(angles.clone()));
        normalized.insert("settings".into(), Value::Object(settings));
        normalized.insert("actions".into(), Value::Array(actions));
        if let Some(sections) = object.get("sections") {
            normalized.insert("sections".into(), sections.clone());
        }
        if let Some(tiles) = object.get("tiles") {
            normalized.insert("tiles".into(), tiles.clone());
        }
        return Ok(ConvertedChart {
            data: Value::Object(normalized),
            skipped: BTreeMap::new(),
            converted: false,
        });
    }

    let mut prepared = source
        .as_object()
        .ok_or("谱面根节点必须为 JSON 对象")?
        .clone();
    let mut settings = Map::new();
    settings.insert("bpm".into(), json!(120.0));
    settings.insert("songFilename".into(), json!(""));
    if let Some(source_settings) = prepared.get("settings").and_then(Value::as_object) {
        for (key, value) in source_settings {
            settings.insert(key.clone(), value.clone());
        }
    }
    prepared.insert("settings".into(), Value::Object(settings));
    if !prepared.contains_key("actions") || prepared.get("actions").is_some_and(Value::is_null) {
        prepared.insert("actions".into(), Value::Array(Vec::new()));
    }

    let mut name = stem_hint.unwrap_or_default().to_ascii_lowercase();
    if prepared
        .get("_source")
        .and_then(|value| value.get("textAssetPath"))
        .and_then(Value::as_str)
        == Some("internallevels/3/main")
    {
        name = "test_chart3".to_owned();
    }
    let timed_move_track_tag = (name == "test_chart3").then_some("step");

    convert_chart(&Value::Object(prepared), timed_move_track_tag)
}

/// 等价实现 `tools/convert_chart.py::convert_chart`，取出模组使用的角度、音频设置、镜头和动作。
pub fn convert_chart(
    source: &Value,
    timed_move_track_tag: Option<&str>,
) -> Result<ConvertedChart, String> {
    let source_object = source.as_object().ok_or("谱面根节点必须为 JSON 对象")?;
    let angle_data = source_object
        .get("angleData")
        .and_then(Value::as_array)
        .ok_or("谱面缺少有效的 angleData 字段")?;
    let source_settings = source_object
        .get("settings")
        .and_then(Value::as_object)
        .ok_or("谱面缺少有效的 settings 字段")?;

    if let Some(pitch) = source_settings.get("pitch") {
        let supported = pitch
            .as_f64()
            .is_some_and(|value| (value - 100.0).abs() < 1e-9);
        if !supported {
            return Err("模组只支持 100% 的歌曲播放速度".into());
        }
    }

    let bpm = source_settings
        .get("bpm")
        .ok_or("settings 缺少 bpm 字段")?
        .clone();
    let song_filename = source_settings
        .get("songFilename")
        .ok_or("settings 缺少 songFilename 字段")?
        .clone();

    let mut settings = Map::new();
    settings.insert("bpm".into(), bpm);
    settings.insert("song_filename".into(), song_filename);
    for &(original, target) in SETTING_FIELDS {
        if let Some(value) = source_settings.get(original) {
            settings.insert(target.into(), value.clone());
        }
    }
    settings.insert("tile_shape".into(), json!("Long"));

    if let Some(version) = source_settings.get("version").and_then(Value::as_f64)
        && version < 11.0
    {
        settings.insert("legacy_cam_relative_to".into(), Value::Bool(true));
    }

    let mut hitbox_tags = HashSet::<String>::new();
    if let Some(decorations) = source_object.get("decorations").and_then(Value::as_array) {
        for decoration in decorations {
            if decoration.get("hitbox").and_then(Value::as_str) == Some("Event")
                && let Some(raw) = decoration.get("hitboxEventTag").and_then(Value::as_str)
            {
                for tag in raw.split_whitespace() {
                    hitbox_tags.insert(tag.to_owned());
                }
            }
        }
    }

    let raw_actions = source_object
        .get("actions")
        .and_then(Value::as_array)
        .ok_or("谱面缺少有效的 actions 数组")?;

    let mut skipped = BTreeMap::<String, usize>::new();
    let mut source_actions = Vec::<&Map<String, Value>>::new();
    for raw_action in raw_actions {
        let action = raw_action.as_object().ok_or("actions 包含非对象条目")?;
        if action.get("active").and_then(Value::as_bool) == Some(false) {
            continue;
        }
        let event_type = action_event_type(action)?;
        if let Some(tag_str) = action.get("eventTag").and_then(Value::as_str)
            && tag_str.split_whitespace().any(|tag| hitbox_tags.contains(tag))
        {
            *skipped.entry(event_type.to_owned()).or_insert(0) += 1;
            continue;
        }
        source_actions.push(action);
    }

    // 由输入或判定触发的屏幕动作不可改在原曲时间轴上自动执行。
    let mut bindings = HashSet::<(i64, String)>::new();
    for action in &source_actions {
        let kind = action_event_type(action)?;
        if kind != "SetInputEvent" && kind != "SetConditionalEvents" {
            continue;
        }
        let floor = action_floor(action)?;
        if kind == "SetInputEvent" {
            if let Some(tag) = non_empty_str(action.get("targetEventTag")) {
                bindings.insert((floor, tag.to_owned()));
            }
        } else {
            for &(original, _) in CONDITIONAL_EVENT_FIELDS {
                if let Some(tag) = non_empty_str(action.get(original)) {
                    bindings.insert((floor, tag.to_owned()));
                }
            }
        }
    }

    let mut kept = Vec::<&Map<String, Value>>::new();
    for action in source_actions {
        let kind = action_event_type(action)?;
        let floor = action_floor(action)?;
        let tag = action.get("eventTag").and_then(Value::as_str).unwrap_or("");
        if SCREEN_EFFECT_TYPES.contains(&kind) && has_screen_binding(floor, tag, &bindings) {
            let reason = format!("{kind}（第 {floor} 砖的输入或判定绑定）");
            *skipped.entry(reason).or_insert(0) += 1;
        } else if kind == "SetFilter" {
            let filter_name = action
                .get("filter")
                .and_then(Value::as_str)
                .unwrap_or("Grayscale");
            if !FILTERS.contains(&filter_name) {
                let raw_display = action
                    .get("filter")
                    .and_then(Value::as_str)
                    .unwrap_or(filter_name);
                let reason = format!("SetFilter（第 {floor} 砖的 {raw_display}）");
                *skipped.entry(reason).or_insert(0) += 1;
            } else {
                kept.push(action);
            }
        } else {
            kept.push(action);
        }
    }

    let dependencies = camera_dependencies(&kept)?;
    let mut actions = Vec::<Map<String, Value>>::new();
    for (index, source_action) in kept.iter().enumerate() {
        let event_type = action_event_type(source_action)?;
        let Some(field_map) = action_fields(event_type) else {
            *skipped.entry(event_type.to_owned()).or_insert(0) += 1;
            continue;
        };
        if DEPENDENCIES.contains(&event_type) && !dependencies.contains(&index) {
            *skipped.entry(event_type.to_owned()).or_insert(0) += 1;
            continue;
        }
        let mut action = Map::new();
        action.insert(
            "floor".into(),
            source_action
                .get("floor")
                .ok_or("动作缺少 floor 字段")?
                .clone(),
        );
        action.insert("event_type".into(), Value::String(event_type.to_owned()));

        if event_type == "SetSpeed" {
            let speed_type = source_action
                .get("speedType")
                .and_then(Value::as_str)
                .ok_or("SetSpeed 缺少 speedType 字段")?
                .to_ascii_lowercase();
            let (original, target) = match speed_type.as_str() {
                "bpm" => ("beatsPerMinute", "beats_per_minute"),
                "multiplier" => ("bpmMultiplier", "bpm_multiplier"),
                other => return Err(format!("不支持的 SetSpeed.speedType：{other}")),
            };
            let speed_value = source_action
                .get(original)
                .ok_or_else(|| format!("SetSpeed 缺少 {original} 字段"))?
                .clone();
            action.insert("speed_type".into(), Value::String(speed_type));
            action.insert(target.into(), speed_value);
        }

        for &(original, target) in field_map {
            if let Some(value) = source_action.get(original) {
                action.insert(target.into(), value.clone());
            }
        }
        actions.push(action);
    }

    // 旧场景的地砖转镜和镜头组件按实际落砖触发。
    if let Some(scene_effects) = source_object
        .get("_sceneOnlyEffects")
        .and_then(Value::as_array)
    {
        for entry in scene_effects {
            let entry = entry.as_object().ok_or("_sceneOnlyEffects 包含非对象条目")?;
            let kind = entry
                .get("type")
                .and_then(Value::as_str)
                .ok_or("_sceneOnlyEffects 缺少 type 字段")?;
            if kind == "scrFloor" {
                let floor = entry
                    .get("floor")
                    .ok_or("scrFloor 缺少 floor 字段")?
                    .clone();
                let rotation = entry
                    .get("fields")
                    .and_then(Value::as_object)
                    .and_then(|fields| fields.get("rotatecamera"))
                    .ok_or("scrFloor 缺少 fields.rotatecamera 字段")?
                    .clone();
                let mut action = Map::new();
                action.insert("floor".into(), floor);
                action.insert("event_type".into(), json!("RotateCamera"));
                action.insert("rotation".into(), rotation);
                actions.push(action);
                continue;
            }
            if !matches!(kind, "ffxJerkCam" | "ffxCamRestore" | "ffxPulseMag") {
                continue;
            }
            let Some(floor) = entry.get("floor").filter(|value| !value.is_null()) else {
                continue;
            };
            let fields = entry
                .get("fields")
                .and_then(Value::as_object)
                .ok_or("场景镜头组件缺少 fields 字段")?;
            if !truthy(fields.get("m_Enabled")) {
                continue;
            }
            let degree_offset = fields
                .get("degreeOffset")
                .ok_or("场景镜头组件缺少 degreeOffset 字段")?
                .clone();
            let mut action = Map::new();
            action.insert("floor".into(), floor.clone());
            action.insert("angle_offset".into(), degree_offset);
            match kind {
                "ffxJerkCam" => {
                    action.insert("event_type".into(), json!("JerkCamera"));
                    action.insert(
                        "size".into(),
                        fields.get("size").ok_or("ffxJerkCam 缺少 size 字段")?.clone(),
                    );
                    action.insert(
                        "should_skew_angle".into(),
                        Value::Bool(truthy(fields.get("shouldSkewAngle"))),
                    );
                }
                "ffxCamRestore" => {
                    action.insert("event_type".into(), json!("RestoreCamera"));
                }
                _ => {
                    if truthy(fields.get("justOnce")) {
                        return Err("ffxPulseMag.justOnce is not supported".into());
                    }
                    action.insert("event_type".into(), json!("SetCameraPulse"));
                    action.insert(
                        "magnitude".into(),
                        fields
                            .get("pulsemag")
                            .ok_or("ffxPulseMag 缺少 pulsemag 字段")?
                            .clone(),
                    );
                }
            }
            actions.push(action);
        }
    }

    actions.extend(scene_track_actions(source_object, angle_data.len())?);

    // 指定标签的轨道动作改走原版按砖入场时刻调度的定时通道。
    if let Some(target_tag) = timed_move_track_tag
        && !target_tag.is_empty()
    {
        for action in &mut actions {
            if action.get("event_type").and_then(Value::as_str) == Some("MoveTrack")
                && action.get("event_tag").and_then(Value::as_str) == Some(target_tag)
            {
                action.remove("event_tag");
            }
        }
    }

    // 旧谱面用 Enabled/Disabled 表示布尔开关。
    normalize_bool_fields(&mut settings);
    for action in &mut actions {
        normalize_bool_fields(action);
    }

    let mut data = Map::new();
    data.insert("angle_data".into(), Value::Array(angle_data.clone()));
    data.insert("settings".into(), Value::Object(settings));
    data.insert(
        "actions".into(),
        Value::Array(actions.into_iter().map(Value::Object).collect()),
    );
    Ok(ConvertedChart {
        data: Value::Object(data),
        skipped,
        converted: true,
    })
}

fn camera_dependencies(source_actions: &[&Map<String, Value>]) -> Result<HashSet<usize>, String> {
    let mut raw_tags = HashSet::<(i64, String)>::new();
    let mut tags = HashSet::<String>::new();
    let mut referenced = HashSet::<(i64, String)>::new();
    let mut track_checkpoint_tags = HashSet::<(i64, String)>::new();
    let mut condition_indices = Vec::<usize>::new();

    for (index, action) in source_actions.iter().enumerate() {
        let kind = action_event_type(action)?;
        let floor = action_floor(action)?;
        if matches!(kind, "MoveCamera" | "ShakeScreen") {
            if let Some(raw_tag) = non_empty_str(action.get("eventTag")) {
                raw_tags.insert((floor, raw_tag.to_owned()));
                for token in raw_tag.split_whitespace() {
                    tags.insert(token.to_owned());
                    referenced.insert((floor, token.to_owned()));
                }
            }
        } else if SCREEN_EFFECT_TYPES.contains(&kind) {
            if let Some(raw_tag) = non_empty_str(action.get("eventTag")) {
                for token in raw_tag.split_whitespace() {
                    referenced.insert((floor, token.to_owned()));
                }
            }
        } else if kind == "MoveTrack" {
            if let Some(raw_tag) = non_empty_str(action.get("eventTag")) {
                track_checkpoint_tags.insert((floor, raw_tag.to_owned()));
            }
        } else if kind == "SetConditionalEvents" {
            condition_indices.push(index);
        }
    }

    let mut selected = HashSet::<usize>::new();
    let keep_conditions = condition_indices.iter().any(|&index| {
        let action = source_actions[index];
        let Ok(floor) = action_floor(action) else {
            return false;
        };
        let has_checkpoint_track = non_empty_str(action.get("onCheckpointTag"))
            .is_some_and(|tag| track_checkpoint_tags.contains(&(floor, tag.to_owned())));
        let has_raw_tag = CONDITIONAL_EVENT_FIELDS.iter().any(|&(key, _)| {
            non_empty_str(action.get(key))
                .is_some_and(|tag| raw_tags.contains(&(floor, tag.to_owned())))
        });
        has_checkpoint_track || has_raw_tag
    });
    if keep_conditions {
        selected.extend(condition_indices);
    }

    let mut input_bindings = HashSet::<(String, String)>::new();
    for action in source_actions {
        let kind = action_event_type(action)?;
        if kind == "SetInputEvent"
            && let Some(target_tag) = non_empty_str(action.get("targetEventTag"))
            && tags.contains(target_tag)
        {
            let target = value_key(action.get("target").ok_or("SetInputEvent 缺少 target 字段")?);
            let state = value_key(action.get("state").ok_or("SetInputEvent 缺少 state 字段")?);
            input_bindings.insert((target, state));
        }
    }

    for (index, action) in source_actions.iter().enumerate() {
        let kind = action_event_type(action)?;
        if kind == "SetInputEvent" {
            let target = value_key(action.get("target").ok_or("SetInputEvent 缺少 target 字段")?);
            let state = value_key(action.get("state").ok_or("SetInputEvent 缺少 state 字段")?);
            if input_bindings.contains(&(target, state)) {
                selected.insert(index);
            }
        } else if kind == "RepeatEvents" {
            let floor = action_floor(action)?;
            if let Some(tag_str) = non_empty_str(action.get("tag"))
                && tag_str
                    .split_whitespace()
                    .any(|token| referenced.contains(&(floor, token.to_owned())))
            {
                selected.insert(index);
            }
        }
    }
    Ok(selected)
}

fn scene_track_actions(
    source: &Map<String, Value>,
    angle_count: usize,
) -> Result<Vec<Map<String, Value>>, String> {
    let last = angle_count as i64;
    let mut changes = HashMap::<i64, &Map<String, Value>>::new();
    let mut tracks = Vec::<Map<String, Value>>::new();

    if let Some(entries) = source.get("_sceneOnlyEffects").and_then(Value::as_array) {
        for entry in entries {
            let entry = entry.as_object().ok_or("_sceneOnlyEffects 包含非对象条目")?;
            let kind = entry
                .get("type")
                .and_then(Value::as_str)
                .ok_or("_sceneOnlyEffects 缺少 type 字段")?;
            if !matches!(kind, "ffxChangeTrack" | "ffxLightBridge" | "ffxDamageRat") {
                continue;
            }
            let Some(floor) = entry.get("floor").and_then(Value::as_i64) else {
                continue;
            };
            let fields = entry
                .get("fields")
                .and_then(Value::as_object)
                .ok_or("场景轨道组件缺少 fields 字段")?;
            if !truthy(fields.get("m_Enabled")) {
                continue;
            }
            if kind == "ffxChangeTrack" {
                changes.entry(floor).or_insert(fields);
                continue;
            }

            let (start, end) = if kind == "ffxLightBridge" {
                let tiles_ahead = fields
                    .get("tilesAhead")
                    .and_then(Value::as_i64)
                    .ok_or("ffxLightBridge 缺少 tilesAhead 字段")?;
                let tile_range = fields
                    .get("tileRange")
                    .and_then(Value::as_i64)
                    .ok_or("ffxLightBridge 缺少 tileRange 字段")?;
                let start = floor + tiles_ahead;
                (start, start + tile_range)
            } else {
                let floor_count = fields
                    .get("floorCount")
                    .and_then(Value::as_i64)
                    .ok_or("ffxDamageRat 缺少 floorCount 字段")?;
                let end = floor - 1;
                (end - floor_count, end)
            };
            let start = start.max(0);
            let end = end.min(last);
            if start > end {
                continue;
            }

            let mut action = Map::new();
            action.insert("floor".into(), json!(floor));
            action.insert(
                "angle_offset".into(),
                fields
                    .get("degreeOffset")
                    .ok_or("场景轨道组件缺少 degreeOffset 字段")?
                    .clone(),
            );
            action.insert("start_tile".into(), json!([start - floor, "ThisTile"]));
            action.insert("end_tile".into(), json!([end - floor, "ThisTile"]));

            if kind == "ffxLightBridge" {
                action.insert("event_type".into(), json!("LightBridge"));
                action.insert("turn_off".into(), Value::Bool(truthy(fields.get("turnOff"))));
                action.insert(
                    "brightness".into(),
                    fields
                        .get("brightness")
                        .ok_or("ffxLightBridge 缺少 brightness 字段")?
                        .clone(),
                );
                let color_hex = fields
                    .get("color")
                    .and_then(|color| color.get("hex"))
                    .ok_or("ffxLightBridge 缺少 color.hex 字段")?
                    .clone();
                action.insert("color".into(), color_hex);
                action.insert("duration".into(), json!(1));
            } else {
                let path_id = fields
                    .get("target")
                    .and_then(|target| target.get("pathId"))
                    .ok_or("ffxDamageRat 缺少 target.pathId 字段")?;
                let target_id = value_to_id_string(path_id);
                let target = source
                    .get("_trackEffectTargets")
                    .and_then(Value::as_object)
                    .and_then(|targets| targets.get(&target_id))
                    .and_then(Value::as_object)
                    .ok_or_else(|| format!("第 {floor} 砖的吸砖目标 {target_id} 缺少坐标定义"))?;
                action.insert("event_type".into(), json!("CollectTrack"));
                action.insert(
                    "target_position".into(),
                    target
                        .get("targetPosition")
                        .ok_or("吸砖目标缺少 targetPosition 字段")?
                        .clone(),
                );
                action.insert(
                    "duration".into(),
                    fields
                        .get("durationBeats")
                        .ok_or("ffxDamageRat 缺少 durationBeats 字段")?
                        .clone(),
                );
                if let Some(target_tile) = target.get("targetTile") {
                    action.insert("target_tile".into(), target_tile.clone());
                }
            }
            tracks.push(action);
        }
    }

    if changes.is_empty() {
        return Ok(tracks);
    }

    #[derive(Clone, PartialEq)]
    struct TrackState {
        color: Option<String>,
        appear: &'static str,
        disappear: &'static str,
        ahead: Value,
        behind: Value,
    }

    let mut previous = TrackState {
        color: None,
        appear: "None",
        disappear: "None",
        ahead: json!(3),
        behind: json!(4),
    };
    let mut color = previous.color.clone();
    let mut appear = previous.appear;
    let mut disappear = previous.disappear;

    for floor in 0..=last {
        let mut ahead = json!(3);
        let mut behind = json!(4);
        if let Some(fields) = changes.get(&floor) {
            let color_type = fields.get("colorType").and_then(Value::as_i64).unwrap_or(-1);
            let pulse_type = fields.get("pulseType").and_then(Value::as_i64).unwrap_or(-1);
            let has_texture = truthy(fields.get("texture").and_then(|t| t.get("pathId")));
            if color_type != 0 || pulse_type != 0 || has_texture {
                return Err(format!("第 {floor} 砖的场景轨道仅支持无贴图和脉冲的单色规则"));
            }
            let raw_color = fields
                .get("color1")
                .and_then(|c| c.get("hex"))
                .and_then(Value::as_str)
                .ok_or_else(|| format!("第 {floor} 砖缺少 color1.hex 字段"))?;
            color = if raw_color == "00000000" {
                None
            } else {
                Some(raw_color.to_owned())
            };
            let appear_id = fields
                .get("animationType")
                .and_then(Value::as_i64)
                .ok_or_else(|| format!("第 {floor} 砖缺少 animationType 字段"))?;
            let disappear_id = fields
                .get("animationType2")
                .and_then(Value::as_i64)
                .ok_or_else(|| format!("第 {floor} 砖缺少 animationType2 字段"))?;
            let mapped_appear = match appear_id {
                0 => "None",
                3 => "Extend",
                6 => "Fade",
                _ => {
                    return Err(format!(
                        "第 {floor} 砖的场景轨道动画未支持：{appear_id}/{disappear_id}"
                    ));
                }
            };
            let mapped_disappear = match disappear_id {
                0 => "None",
                3 => "Retract",
                6 => "Fade",
                _ => {
                    return Err(format!(
                        "第 {floor} 砖的场景轨道动画未支持：{appear_id}/{disappear_id}"
                    ));
                }
            };
            appear = mapped_appear;
            disappear = mapped_disappear;
            ahead = if appear != "None" {
                fields
                    .get("tilesAhead")
                    .ok_or_else(|| format!("第 {floor} 砖缺少 tilesAhead 字段"))?
                    .clone()
            } else {
                json!(3)
            };
            behind = if disappear != "None" {
                fields
                    .get("tilesBehind")
                    .ok_or_else(|| format!("第 {floor} 砖缺少 tilesBehind 字段"))?
                    .clone()
            } else {
                json!(4)
            };
        }

        let current = TrackState {
            color: color.clone(),
            appear,
            disappear,
            ahead,
            behind,
        };
        if current != previous {
            let mut action = Map::new();
            action.insert("floor".into(), json!(floor));
            action.insert("event_type".into(), json!("ChangeTrack"));
            if current.color != previous.color {
                action.insert(
                    "track_color".into(),
                    current
                        .color
                        .clone()
                        .map_or(Value::Null, Value::String),
                );
            }
            if current.appear != previous.appear {
                action.insert("track_animation".into(), json!(current.appear));
            }
            if current.disappear != previous.disappear {
                action.insert("track_disappear_animation".into(), json!(current.disappear));
            }
            if current.ahead != previous.ahead {
                action.insert("beats_ahead".into(), current.ahead.clone());
            }
            if current.behind != previous.behind {
                action.insert("beats_behind".into(), current.behind.clone());
            }
            tracks.push(action);
            previous = current;
        }
    }

    Ok(tracks)
}

fn action_fields(event_type: &str) -> Option<&'static [(&'static str, &'static str)]> {
    Some(match event_type {
        "SetSpeed" => &[("angleOffset", "angle_offset")],
        "Twirl" => &[],
        "Checkpoint" => &[("tileOffset", "tile_offset")],
        "Pause" => &[("duration", "duration"), ("countdownTicks", "countdown_ticks")],
        "MoveCamera" => &[
            ("duration", "duration"),
            ("relativeTo", "relative_to"),
            ("position", "position"),
            ("rotation", "rotation"),
            ("zoom", "zoom"),
            ("angleOffset", "angle_offset"),
            ("ease", "ease"),
            ("dontDisable", "dont_disable"),
            ("minVfxOnly", "min_vfx_only"),
            ("eventTag", "event_tag"),
            ("playerRoll", "player_roll"),
            ("playerFovOffset", "player_fov_offset"),
        ],
        "ShakeScreen" => &[
            ("duration", "duration"),
            ("strength", "strength"),
            ("intensity", "intensity"),
            ("fadeOut", "fade_out"),
            ("angleOffset", "angle_offset"),
            ("ease", "ease"),
            ("eventTag", "event_tag"),
            ("playerStrength", "player_strength"),
        ],
        "Flash" => &[
            ("duration", "duration"),
            ("angleOffset", "angle_offset"),
            ("ease", "ease"),
            ("eventTag", "event_tag"),
            ("plane", "plane"),
            ("startColor", "start_color"),
            ("startOpacity", "start_opacity"),
            ("endColor", "end_color"),
            ("endOpacity", "end_opacity"),
        ],
        "SetFilter" => &[
            ("duration", "duration"),
            ("angleOffset", "angle_offset"),
            ("ease", "ease"),
            ("eventTag", "event_tag"),
            ("filter", "filter"),
            ("enabled", "enabled"),
            ("intensity", "intensity"),
            ("disableOthers", "disable_others"),
        ],
        "Bloom" => &[
            ("duration", "duration"),
            ("angleOffset", "angle_offset"),
            ("ease", "ease"),
            ("eventTag", "event_tag"),
            ("enabled", "enabled"),
            ("threshold", "threshold"),
            ("intensity", "intensity"),
            ("color", "color"),
        ],
        "PositionTrack" => &[
            ("positionOffset", "position_offset"),
            ("relativeTo", "relative_to"),
            ("rotation", "rotation"),
            ("scale", "scale"),
            ("opacity", "opacity"),
            ("justThisTile", "just_this_tile"),
            ("editorOnly", "editor_only"),
            ("stickToFloors", "stick_to_floors"),
        ],
        "MoveTrack" => &[
            ("startTile", "start_tile"),
            ("endTile", "end_tile"),
            ("gapLength", "gap_length"),
            ("duration", "duration"),
            ("angleOffset", "angle_offset"),
            ("positionOffset", "position_offset"),
            ("rotationOffset", "rotation_offset"),
            ("scale", "scale"),
            ("opacity", "opacity"),
            ("ease", "ease"),
            ("maxVfxOnly", "max_vfx_only"),
            ("eventTag", "event_tag"),
        ],
        "ColorTrack" => &[
            ("trackColor", "track_color"),
            ("trackColorType", "track_color_type"),
            ("justThisTile", "just_this_tile"),
        ],
        "AnimateTrack" => &[
            ("trackAnimation", "track_animation"),
            ("trackDisappearAnimation", "track_disappear_animation"),
            ("beatsAhead", "beats_ahead"),
            ("beatsBehind", "beats_behind"),
            ("justThisTile", "just_this_tile"),
        ],
        "ChangeTrack" => &[
            ("trackColor", "track_color"),
            ("trackColorType", "track_color_type"),
            ("trackAnimation", "track_animation"),
            ("trackDisappearAnimation", "track_disappear_animation"),
            ("beatsAhead", "beats_ahead"),
            ("beatsBehind", "beats_behind"),
            ("justThisTile", "just_this_tile"),
        ],
        "LightBridge" => &[
            ("startTile", "start_tile"),
            ("endTile", "end_tile"),
            ("gapLength", "gap_length"),
            ("duration", "duration"),
            ("angleOffset", "angle_offset"),
            ("brightness", "brightness"),
            ("color", "color"),
            ("turnOff", "turn_off"),
        ],
        "CollectTrack" => &[
            ("startTile", "start_tile"),
            ("endTile", "end_tile"),
            ("gapLength", "gap_length"),
            ("duration", "duration"),
            ("angleOffset", "angle_offset"),
            ("targetPosition", "target_position"),
            ("targetTile", "target_tile"),
            ("rotation", "rotation"),
        ],
        "RepeatEvents" => &[
            ("repeatType", "repeat_type"),
            ("repetitions", "repetitions"),
            ("floorCount", "floor_count"),
            ("interval", "interval"),
            ("gapLength", "gap_length"),
            ("executeOnCurrentFloor", "execute_on_current_floor"),
            ("tag", "tag"),
        ],
        "SetConditionalEvents" => CONDITIONAL_EVENT_FIELDS,
        "SetInputEvent" => &[
            ("target", "target"),
            ("state", "state"),
            ("targetEventTag", "target_event_tag"),
            ("ignoreInput", "ignore_input"),
            ("angleOffset", "angle_offset"),
        ],
        _ => return None,
    })
}

fn action_event_type(action: &Map<String, Value>) -> Result<&str, String> {
    action
        .get("eventType")
        .and_then(Value::as_str)
        .ok_or_else(|| "动作缺少 eventType 字段".into())
}

fn action_floor(action: &Map<String, Value>) -> Result<i64, String> {
    action
        .get("floor")
        .and_then(Value::as_i64)
        .ok_or_else(|| "动作缺少有效的整数 floor 字段".into())
}

fn non_empty_str(value: Option<&Value>) -> Option<&str> {
    value.and_then(Value::as_str).filter(|text| !text.is_empty())
}

fn has_screen_binding(floor: i64, tag: &str, bindings: &HashSet<(i64, String)>) -> bool {
    if tag.is_empty() {
        return false;
    }
    if bindings.contains(&(floor, tag.to_owned())) {
        return true;
    }
    tag.split_whitespace()
        .any(|token| bindings.contains(&(floor, token.to_owned())))
}

fn normalize_bool_fields(entry: &mut Map<String, Value>) {
    for &field in BOOL_FIELDS {
        if let Some(raw) = entry.get(field).and_then(Value::as_str)
            && matches!(raw, "Enabled" | "Disabled")
        {
            entry.insert(field.into(), Value::Bool(raw == "Enabled"));
        }
    }
}

fn truthy(value: Option<&Value>) -> bool {
    match value {
        Some(Value::Bool(flag)) => *flag,
        Some(Value::Number(num)) => num.as_f64().is_some_and(|n| n != 0.0),
        Some(Value::String(text)) => !text.is_empty(),
        Some(Value::Array(items)) => !items.is_empty(),
        Some(Value::Object(map)) => !map.is_empty(),
        _ => false,
    }
}

fn value_key(value: &Value) -> String {
    value
        .as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| value.to_string())
}

fn value_to_id_string(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Number(num) => num.to_string(),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{convert_chart, convert_imported_chart, is_converted_chart};

    #[test]
    fn converts_adofai_settings_events_screen_effects_and_dependencies() {
        let source = json!({
            "angleData": [0, 90, 180, 999, 0],
            "settings": {
                "version": 10,
                "song": "Demo",
                "artist": "Composer",
                "songFilename": "demo.ogg",
                "bpm": 140.0,
                "pitch": 100,
                "offset": 12,
                "separateCountdownTime": "Enabled",
                "stickToFloors": "Disabled"
            },
            "decorations": [
                { "hitbox": "Event", "hitboxEventTag": "hit_cam" }
            ],
            "actions": [
                { "floor": 1, "eventType": "SetSpeed", "speedType": "Bpm", "beatsPerMinute": 160.0, "angleOffset": 0 },
                { "floor": 1, "eventType": "SetSpeed", "speedType": "Multiplier", "bpmMultiplier": 0.5, "active": false },
                { "floor": 2, "eventType": "MoveCamera", "duration": 2, "zoom": 120, "eventTag": "cam_a", "playerRoll": 15 },
                { "floor": 2, "eventType": "MoveCamera", "duration": 1, "eventTag": "hit_cam" },
                { "floor": 2, "eventType": "RepeatEvents", "repeatType": "Beat", "repetitions": 2, "interval": 1, "tag": "cam_a", "executeOnCurrentFloor": "Enabled" },
                { "floor": 2, "eventType": "RepeatEvents", "repeatType": "Beat", "repetitions": 2, "interval": 1, "tag": "unused" },
                { "floor": 2, "eventType": "Flash", "plane": "Foreground", "startColor": "ffffff", "startOpacity": 100, "endColor": "000000", "endOpacity": 0, "eventTag": "flash_repeat" },
                { "floor": 2, "eventType": "RepeatEvents", "repeatType": "Beat", "repetitions": 1, "interval": 1, "tag": "flash_repeat" },
                { "floor": 3, "eventType": "SetInputEvent", "target": "Any", "state": "Down", "targetEventTag": "bound_flash", "ignoreInput": "Enabled" },
                { "floor": 3, "eventType": "Flash", "eventTag": "bound_flash" },
                { "floor": 3, "eventType": "SetFilter", "filter": "Glitch", "enabled": "Enabled", "intensity": 80, "disableOthers": "Disabled" },
                { "floor": 3, "eventType": "SetFilter", "filter": "UnknownFx", "enabled": true },
                { "floor": 4, "eventType": "Bloom", "enabled": "Enabled", "threshold": 50, "intensity": 120, "color": "ff88aa" },
                { "floor": 4, "eventType": "CustomBackground" }
            ]
        });

        let result = convert_chart(&source, None).expect("convert should succeed");
        assert!(result.converted);
        assert!(is_converted_chart(&result.data));
        assert_eq!(result.data["settings"]["bpm"], json!(140.0));
        assert_eq!(result.data["settings"]["song_filename"], json!("demo.ogg"));
        assert_eq!(result.data["settings"]["tile_shape"], json!("Long"));
        assert_eq!(result.data["settings"]["legacy_cam_relative_to"], json!(true));
        assert_eq!(result.data["settings"]["separate_countdown_time"], json!(true));
        assert_eq!(result.data["settings"]["stick_to_floors"], json!(false));

        let actions = result.data["actions"].as_array().unwrap();
        let types: Vec<&str> = actions
            .iter()
            .map(|a| a["event_type"].as_str().unwrap())
            .collect();
        assert_eq!(
            types,
            vec![
                "SetSpeed",
                "MoveCamera",
                "RepeatEvents",
                "Flash",
                "RepeatEvents",
                "SetFilter",
                "Bloom",
            ]
        );
        assert_eq!(actions[0]["speed_type"], json!("bpm"));
        assert_eq!(actions[0]["beats_per_minute"], json!(160.0));
        assert_eq!(actions[1]["player_roll"], json!(15));
        assert_eq!(actions[2]["execute_on_current_floor"], json!(true));
        assert_eq!(actions[5]["enabled"], json!(true));
        assert_eq!(actions[5]["disable_others"], json!(false));
        assert_eq!(actions[6]["enabled"], json!(true));

        assert_eq!(result.skipped.get("MoveCamera"), Some(&1));
        assert_eq!(result.skipped.get("RepeatEvents"), Some(&1));
        assert_eq!(result.skipped.get("SetInputEvent"), Some(&1));
        assert_eq!(result.skipped.get("CustomBackground"), Some(&1));
        assert_eq!(
            result.skipped.get("Flash（第 3 砖的输入或判定绑定）"),
            Some(&1)
        );
        assert_eq!(
            result.skipped.get("SetFilter（第 3 砖的 UnknownFx）"),
            Some(&1)
        );
    }

    #[test]
    fn rejects_non_100_pitch() {
        let source = json!({
            "angleData": [0],
            "settings": { "bpm": 120, "songFilename": "", "pitch": 125 },
            "actions": []
        });
        let err = convert_chart(&source, None).unwrap_err();
        assert!(err.contains("100%"));
    }

    #[test]
    fn keeps_already_converted_chart_without_reconverting() {
        let source = json!({
            "angle_data": [0.0, 90.0],
            "settings": { "bpm": 128.0, "song_filename": "song.ogg", "stick_to_floors": "Enabled" },
            "actions": [{ "floor": 1, "event_type": "Twirl" }]
        });
        let result = convert_imported_chart(&source, None).unwrap();
        assert!(!result.converted);
        assert!(result.skipped.is_empty());
        assert_eq!(result.data["settings"]["stick_to_floors"], json!(true));
        assert_eq!(result.data["settings"]["tile_shape"], json!("Long"));
    }

    #[test]
    fn converts_scene_only_effects_and_timed_move_track_tag() {
        let source = json!({
            "angleData": [0, 0, 0, 0],
            "settings": { "bpm": 120, "songFilename": "scene.ogg" },
            "actions": [
                { "floor": 1, "eventType": "MoveTrack", "startTile": [0, "ThisTile"], "endTile": [1, "ThisTile"], "eventTag": "step" },
                { "floor": 2, "eventType": "SetConditionalEvents", "onCheckpointTag": "cp_track" },
                { "floor": 2, "eventType": "MoveTrack", "startTile": [0, "ThisTile"], "endTile": [0, "ThisTile"], "eventTag": "cp_track" }
            ],
            "_trackEffectTargets": {
                "42": { "targetPosition": [1.0, 2.0], "targetTile": 3 }
            },
            "_sceneOnlyEffects": [
                { "type": "scrFloor", "floor": 1, "fields": { "rotatecamera": 45 } },
                { "type": "ffxJerkCam", "floor": 2, "fields": { "m_Enabled": 1, "degreeOffset": 0, "size": 1.2, "shouldSkewAngle": 1 } },
                { "type": "ffxCamRestore", "floor": 3, "fields": { "m_Enabled": 1, "degreeOffset": 90 } },
                { "type": "ffxPulseMag", "floor": 3, "fields": { "m_Enabled": 1, "degreeOffset": 0, "justOnce": 0, "pulsemag": 1.5 } },
                { "type": "ffxLightBridge", "floor": 1, "fields": { "m_Enabled": 1, "tilesAhead": 0, "tileRange": 2, "degreeOffset": 0, "turnOff": 0, "brightness": 1.0, "color": { "hex": "ff0000" } } },
                { "type": "ffxDamageRat", "floor": 3, "fields": { "m_Enabled": 1, "floorCount": 1, "degreeOffset": 0, "durationBeats": 2, "target": { "pathId": 42 } } },
                { "type": "ffxChangeTrack", "floor": 1, "fields": { "m_Enabled": 1, "colorType": 0, "pulseType": 0, "texture": { "pathId": 0 }, "color1": { "hex": "112233ff" }, "animationType": 3, "animationType2": 6, "tilesAhead": 5, "tilesBehind": 6 } }
            ]
        });

        let result = convert_chart(&source, Some("step")).unwrap();
        let actions = result.data["actions"].as_array().unwrap();
        assert!(actions[0].get("event_tag").is_none());
        let kinds: Vec<&str> = actions
            .iter()
            .map(|a| a["event_type"].as_str().unwrap())
            .collect();
        assert!(kinds.contains(&"SetConditionalEvents"));
        assert!(kinds.contains(&"RotateCamera"));
        assert!(kinds.contains(&"JerkCamera"));
        assert!(kinds.contains(&"RestoreCamera"));
        assert!(kinds.contains(&"SetCameraPulse"));
        assert!(kinds.contains(&"LightBridge"));
        assert!(kinds.contains(&"CollectTrack"));
        assert!(kinds.contains(&"ChangeTrack"));
    }

    #[test]
    fn matches_python_convert_chart_on_all_repo_assets() {
        use std::{fs, path::PathBuf, process::Command};

        let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
        let charts_dir = repo.join("assets/charts");
        let python = if cfg!(target_os = "windows") {
            repo.join(".venv/Scripts/python.exe")
        } else {
            repo.join(".venv/bin/python")
        };
        if !charts_dir.is_dir() || !python.is_file() {
            return;
        }

        let mut files: Vec<PathBuf> = fs::read_dir(&charts_dir)
            .unwrap()
            .filter_map(|entry| entry.ok().map(|e| e.path()))
            .filter(|path| path.is_file())
            .collect();
        files.sort();
        assert!(!files.is_empty());

        let py_script = r#"
import json, sys
from pathlib import Path
sys.path.insert(0, str(Path(sys.argv[1]) / "tools"))
import convert_chart as cc
out = {}
for raw in sys.argv[2:]:
    p = Path(raw)
    src = json.loads(p.read_text(encoding="utf-8-sig"))
    tag = "step" if p.stem.lower() == "test_chart3" else None
    data, skipped = cc.convert_chart(src, tag)
    out[p.name] = {"data": data, "skipped": dict(skipped)}
print(json.dumps(out, ensure_ascii=False))
"#;
        let output = Command::new(&python)
            .arg("-c")
            .arg(py_script)
            .arg(&repo)
            .args(&files)
            .output()
            .expect("run python convert_chart");
        assert!(
            output.status.success(),
            "python convert_chart failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let expected: serde_json::Value =
            serde_json::from_slice(&output.stdout).expect("parse python output");

        for file in &files {
            let name = file.file_name().unwrap().to_str().unwrap();
            let raw = fs::read(file).unwrap();
            let source: serde_json::Value =
                serde_json::from_slice(raw.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&raw)).unwrap();
            let tag = file
                .file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.eq_ignore_ascii_case("test_chart3"))
                .then_some("step");
            let actual = convert_chart(&source, tag)
                .unwrap_or_else(|err| panic!("Rust convert_chart failed on {name}: {err}"));
            let py_entry = &expected[name];
            assert_eq!(
                actual.data, py_entry["data"],
                "converted data mismatch on {name}"
            );
            let actual_skipped = serde_json::to_value(&actual.skipped).unwrap();
            assert_eq!(
                actual_skipped, py_entry["skipped"],
                "skipped actions mismatch on {name}"
            );
        }
    }
}
