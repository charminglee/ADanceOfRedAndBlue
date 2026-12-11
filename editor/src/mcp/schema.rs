use serde_json::{Map, Value, json};

use crate::{
    builder::model::supports_terminal_event,
    convert::{SETTING_FIELDS, SUPPORTED_EVENT_TYPES, SUPPORTED_FILTERS, action_fields},
};

pub const SUPPORTED_EASES: &[&str] = &[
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

pub const CAMERA_TARGETS: &[&str] = &["Arcade", "Player", "Both"];
pub const CAMERA_RELATIVE_TO: &[&str] = &[
    "Player",
    "Tile",
    "Global",
    "LastPosition",
    "LastPositionNoRotation",
];
pub const TRACK_ANIMATIONS: &[&str] = &["None", "Fade", "Extend"];
pub const TRACK_DISAPPEAR_ANIMATIONS: &[&str] = &["None", "Fade", "Retract"];
pub const FLASH_PLANES: &[&str] = &["Background", "Foreground"];
pub const TILE_REF_ANCHORS: &[&str] = &["ThisTile", "Start", "End"];

const EXTRA_ALLOWED_SETTINGS: &[(&str, &str)] = &[
    ("bpm", "bpm"),
    ("songFilename", "song_filename"),
    ("song_filename", "song_filename"),
    ("tileShape", "tile_shape"),
    ("tile_shape", "tile_shape"),
    ("audioSegmentTiming", "audio_segment_timing"),
    ("audio_segment_timing", "audio_segment_timing"),
];

const BOOL_KEYS: &[&str] = &[
    "separate_countdown_time",
    "follow_speed_changes",
    "player_rotation_and_shake",
    "pulse_on_floor",
    "player_pulse_on_floor",
    "start_cam_low_vfx",
    "legacy_cam_relative_to",
    "dont_disable",
    "min_vfx_only",
    "fade_out",
    "just_this_tile",
    "editor_only",
    "stick_to_floors",
    "max_vfx_only",
    "turn_off",
    "enabled",
    "disable_others",
];

fn normalize_bool_value(value: &Value) -> Option<Value> {
    match value {
        Value::Bool(flag) => Some(Value::Bool(*flag)),
        Value::String(text) if text == "Enabled" => Some(Value::Bool(true)),
        Value::String(text) if text == "Disabled" => Some(Value::Bool(false)),
        _ => None,
    }
}

/// 按转换器 SETTING_FIELDS 白名单校验并规范化 settings 局部补丁（兼容驼峰与蛇形）。
pub fn normalize_settings_patch(patch: &Map<String, Value>) -> Result<Map<String, Value>, String> {
    let mut normalized = Map::new();
    for (raw_key, raw_value) in patch {
        let target_key = SETTING_FIELDS
            .iter()
            .find_map(|&(orig, snake)| (raw_key == orig || raw_key == snake).then_some(snake))
            .or_else(|| {
                EXTRA_ALLOWED_SETTINGS
                    .iter()
                    .find_map(|&(orig, snake)| (raw_key == orig || raw_key == snake).then_some(snake))
            })
            .ok_or_else(|| format!("不支持的 settings 字段：{raw_key}"))?;

        if raw_value.is_null() {
            if matches!(target_key, "bpm" | "song_filename" | "tile_shape") {
                return Err(format!("settings.{target_key} 不可设为 null"));
            }
            normalized.insert(target_key.to_owned(), Value::Null);
            continue;
        }

        let value = if BOOL_KEYS.contains(&target_key) {
            normalize_bool_value(raw_value)
                .ok_or_else(|| format!("settings.{target_key} 必须为布尔值"))?
        } else {
            raw_value.clone()
        };

        match target_key {
            "bpm" => {
                let bpm = value
                    .as_f64()
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .ok_or("settings.bpm 必须为正数")?;
                normalized.insert("bpm".into(), json!(bpm));
            }
            "tile_shape" => {
                let shape = value
                    .as_str()
                    .ok_or("settings.tile_shape 必须为字符串")?;
                if shape != "Long" {
                    return Err("本项目仅支持 tile_shape = \"Long\"".into());
                }
                normalized.insert("tile_shape".into(), json!("Long"));
            }
            "camera_rotation_target" | "camera_shake_target" | "camera_pulse_target" => {
                let target = value
                    .as_str()
                    .ok_or_else(|| format!("settings.{target_key} 必须为字符串"))?;
                if !CAMERA_TARGETS.contains(&target) {
                    return Err(format!(
                        "settings.{target_key} 仅支持 {:?}",
                        CAMERA_TARGETS
                    ));
                }
                normalized.insert(target_key.into(), json!(target));
            }
            "relative_to" => {
                let rel = value
                    .as_str()
                    .ok_or("settings.relative_to 必须为字符串")?;
                if !matches!(rel, "Player" | "Tile" | "Global") {
                    return Err(
                        "初始镜头 settings.relative_to 仅支持 \"Player\"、\"Tile\" 或 \"Global\""
                            .into(),
                    );
                }
                normalized.insert(target_key.into(), json!(rel));
            }
            _ => {
                normalized.insert(target_key.to_owned(), value);
            }
        }
    }
    Ok(normalized)
}

/// 按转换器 ACTION_FIELDS 白名单校验并规范化单条事件（严格限定 16 种支持事件）。
pub fn normalize_action(raw: &Value, max_floor: usize) -> Result<Map<String, Value>, String> {
    let map = raw
        .as_object()
        .ok_or("事件条目必须是 JSON 对象")?;

    let event_type = map
        .get("event_type")
        .or_else(|| map.get("eventType"))
        .and_then(Value::as_str)
        .ok_or("事件缺少字符串字段 event_type")?;

    let field_map = action_fields(event_type).ok_or_else(|| {
        format!(
            "不支持的事件类型：{event_type}。仅支持转换器允许的 16 种事件：{}",
            SUPPORTED_EVENT_TYPES.join(", ")
        )
    })?;

    let floor = map
        .get("floor")
        .and_then(Value::as_u64)
        .and_then(|v| usize::try_from(v).ok())
        .ok_or_else(|| format!("{event_type} 缺少有效的非负整数 floor"))?;
    if floor > max_floor {
        return Err(format!(
            "{event_type} 的 floor={floor} 超出当前轨道范围（0..={max_floor}）"
        ));
    }
    if floor == max_floor && !supports_terminal_event(event_type) {
        return Err(format!("终点砖不支持 {event_type}"));
    }

    let mut out = Map::new();
    out.insert("floor".into(), json!(floor));
    out.insert("event_type".into(), json!(event_type));

    let mut speed_type: Option<String> = None;
    let mut speed_bpm: Option<f64> = None;
    let mut speed_mul: Option<f64> = None;

    for (raw_key, raw_value) in map {
        if matches!(raw_key.as_str(), "floor" | "event_type" | "eventType") {
            continue;
        }
        if event_type == "SetSpeed" {
            match raw_key.as_str() {
                "speed_type" | "speedType" => {
                    let st = raw_value
                        .as_str()
                        .ok_or("SetSpeed.speed_type 必须为字符串")?
                        .to_ascii_lowercase();
                    if st != "bpm" && st != "multiplier" {
                        return Err(format!("不支持的 SetSpeed.speed_type：{st}（仅支持 bpm 或 multiplier）"));
                    }
                    speed_type = Some(st);
                    continue;
                }
                "beats_per_minute" | "beatsPerMinute" => {
                    let bpm = raw_value
                        .as_f64()
                        .filter(|v| v.is_finite() && *v > 0.0)
                        .ok_or("SetSpeed.beats_per_minute 必须为正数")?;
                    speed_bpm = Some(bpm);
                    continue;
                }
                "bpm_multiplier" | "bpmMultiplier" => {
                    let mul = raw_value
                        .as_f64()
                        .filter(|v| v.is_finite() && *v > 0.0)
                        .ok_or("SetSpeed.bpm_multiplier 必须为正数")?;
                    speed_mul = Some(mul);
                    continue;
                }
                _ => {}
            }
        }

        let target_key = field_map
            .iter()
            .find_map(|&(orig, snake)| (raw_key == orig || raw_key == snake).then_some(snake))
            .ok_or_else(|| {
                let allowed: Vec<&str> = field_map.iter().map(|&(_, s)| s).collect();
                format!(
                    "{event_type} 不支持字段 {raw_key}。允许字段：{}",
                    if allowed.is_empty() {
                        "(无专属字段)".to_owned()
                    } else {
                        allowed.join(", ")
                    }
                )
            })?;

        let value = if BOOL_KEYS.contains(&target_key) {
            normalize_bool_value(raw_value)
                .ok_or_else(|| format!("{event_type}.{target_key} 必须为布尔值"))?
        } else {
            raw_value.clone()
        };

        validate_event_field(event_type, target_key, &value)?;
        out.insert(target_key.to_owned(), value);
    }

    if event_type == "SetSpeed" {
        let inferred_type = match (speed_type, speed_bpm, speed_mul) {
            (Some(st), _, _) => st,
            (None, Some(_), None) => "bpm".to_owned(),
            (None, None, Some(_)) => "multiplier".to_owned(),
            _ => return Err("SetSpeed 必须指定 speed_type（bpm 或 multiplier）及对应数值".into()),
        };
        out.insert("speed_type".into(), json!(inferred_type));
        if inferred_type == "bpm" {
            let bpm = speed_bpm.ok_or("SetSpeed(speed_type=bpm) 缺少 beats_per_minute")?;
            out.insert("beats_per_minute".into(), json!(bpm));
        } else {
            let mul = speed_mul.ok_or("SetSpeed(speed_type=multiplier) 缺少 bpm_multiplier")?;
            out.insert("bpm_multiplier".into(), json!(mul));
        }
    }

    if event_type == "SetFilter" {
        let filter_name = out
            .get("filter")
            .and_then(Value::as_str)
            .unwrap_or("Grayscale");
        if !SUPPORTED_FILTERS.contains(&filter_name) {
            return Err(format!(
                "不支持的滤镜：{filter_name}。仅支持 21 种原生滤镜：{}",
                SUPPORTED_FILTERS.join(", ")
            ));
        }
    }

    Ok(out)
}

fn validate_event_field(event_type: &str, field: &str, value: &Value) -> Result<(), String> {
    match field {
        "ease" => {
            let ease = value
                .as_str()
                .ok_or_else(|| format!("{event_type}.ease 必须为字符串"))?;
            if !SUPPORTED_EASES.contains(&ease) {
                return Err(format!("不支持的缓动类型：{ease}"));
            }
        }
        "filter" if event_type == "SetFilter" => {
            let name = value
                .as_str()
                .ok_or("SetFilter.filter 必须为字符串")?;
            if !SUPPORTED_FILTERS.contains(&name) {
                return Err(format!(
                    "不支持的滤镜：{name}。允许值：{}",
                    SUPPORTED_FILTERS.join(", ")
                ));
            }
        }
        "plane" if event_type == "Flash" => {
            let plane = value.as_str().ok_or("Flash.plane 必须为字符串")?;
            if !FLASH_PLANES.contains(&plane) {
                return Err("Flash.plane 仅支持 \"Background\" 或 \"Foreground\"".into());
            }
        }
        "relative_to" if event_type == "MoveCamera" => {
            let rel = value
                .as_str()
                .ok_or("MoveCamera.relative_to 必须为字符串")?;
            if !CAMERA_RELATIVE_TO.contains(&rel) {
                return Err(format!(
                    "MoveCamera.relative_to 仅支持 {:?}",
                    CAMERA_RELATIVE_TO
                ));
            }
        }
        "relative_to" if event_type == "PositionTrack" => {
            validate_tile_ref(event_type, field, value)?;
        }
        "start_tile" | "end_tile" | "target_tile" => {
            validate_tile_ref(event_type, field, value)?;
        }
        "track_color_type" => {
            let kind = value
                .as_str()
                .ok_or_else(|| format!("{event_type}.track_color_type 必须为字符串"))?;
            if kind != "Single" {
                return Err(format!("{event_type}.track_color_type 仅支持 \"Single\""));
            }
        }
        "track_animation" => {
            let anim = value
                .as_str()
                .ok_or_else(|| format!("{event_type}.track_animation 必须为字符串"))?;
            if !TRACK_ANIMATIONS.contains(&anim) {
                return Err(format!(
                    "{event_type}.track_animation 仅支持 {:?}",
                    TRACK_ANIMATIONS
                ));
            }
        }
        "track_disappear_animation" => {
            let anim = value
                .as_str()
                .ok_or_else(|| format!("{event_type}.track_disappear_animation 必须为字符串"))?;
            if !TRACK_DISAPPEAR_ANIMATIONS.contains(&anim) {
                return Err(format!(
                    "{event_type}.track_disappear_animation 仅支持 {:?}",
                    TRACK_DISAPPEAR_ANIMATIONS
                ));
            }
        }
        _ => {}
    }
    Ok(())
}

fn validate_tile_ref(event_type: &str, field: &str, value: &Value) -> Result<(), String> {
    if field == "target_tile" && value.is_i64() {
        return Ok(());
    }
    let arr = value
        .as_array()
        .filter(|items| items.len() == 2)
        .ok_or_else(|| format!("{event_type}.{field} 必须为 [offset, \"ThisTile\"|\"Start\"|\"End\"]"))?;
    if !arr[0].is_i64() {
        return Err(format!("{event_type}.{field}[0] 必须为整数偏移"));
    }
    let anchor = arr[1]
        .as_str()
        .ok_or_else(|| format!("{event_type}.{field}[1] 必须为字符串锚点"))?;
    if !TILE_REF_ANCHORS.contains(&anchor) {
        return Err(format!(
            "{event_type}.{field}[1] 仅支持 {:?}",
            TILE_REF_ANCHORS
        ));
    }
    Ok(())
}

/// 生成 `adrb://schema/events` 资源内容。
pub fn events_schema_document() -> Value {
    let mut events = Map::new();
    for &event_type in SUPPORTED_EVENT_TYPES {
        let mut fields: Vec<Value> = Vec::new();
        if event_type == "SetSpeed" {
            fields.push(json!({ "name": "speed_type", "camel": "speedType", "values": ["bpm", "multiplier"] }));
            fields.push(json!({ "name": "beats_per_minute", "camel": "beatsPerMinute", "type": "number" }));
            fields.push(json!({ "name": "bpm_multiplier", "camel": "bpmMultiplier", "type": "number" }));
        }
        if let Some(pairs) = action_fields(event_type) {
            for &(orig, snake) in pairs {
                fields.push(json!({ "name": snake, "camel": orig }));
            }
        }
        events.insert(event_type.to_owned(), json!({ "fields": fields }));
    }

    let settings: Vec<Value> = SETTING_FIELDS
        .iter()
        .map(|&(orig, snake)| json!({ "name": snake, "camel": orig }))
        .collect();

    json!({
        "supported_event_count": SUPPORTED_EVENT_TYPES.len(),
        "supported_events": SUPPORTED_EVENT_TYPES,
        "common_fields": ["floor", "event_type"],
        "events": events,
        "settings_fields": settings,
        "note": "RepeatEvents、SetConditionalEvents、SetInputEvent 已被转换器过滤，不予支持。"
    })
}

/// 生成 `adrb://schema/enums` 资源内容。
pub fn enums_schema_document() -> Value {
    json!({
        "supported_event_types": SUPPORTED_EVENT_TYPES,
        "filters": SUPPORTED_FILTERS,
        "eases": SUPPORTED_EASES,
        "camera_targets": CAMERA_TARGETS,
        "camera_relative_to": CAMERA_RELATIVE_TO,
        "track_animations": TRACK_ANIMATIONS,
        "track_disappear_animations": TRACK_DISAPPEAR_ANIMATIONS,
        "flash_planes": FLASH_PLANES,
        "tile_ref_anchors": TILE_REF_ANCHORS,
        "tile_shape": ["Long"],
    })
}

fn tool(name: &str, description: &str, input_schema: Value) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": input_schema,
    })
}

/// 返回全部 31 个 MCP Tools 的定义列表。
pub fn tool_definitions() -> Value {
    json!([
        // 一、工程与会话管理
        tool(
            "create_project",
            "在 ADRB Editor 中新建空白 .adrb 谱面工程并实时同步到界面。",
            json!({
                "type": "object",
                "properties": {
                    "title": { "type": "string", "description": "曲目显示标题" },
                    "bpm": { "type": "number", "description": "初始 BPM，默认 120" },
                    "artist": { "type": "string", "description": "音乐作者" },
                    "charter": { "type": "string", "description": "谱师名称" }
                }
            })
        ),
        tool(
            "open_project",
            "打开 .adrb 工程，或导入 .adofai / .json / .txt / .py 谱面（自动经转换器规范化并实时显示在编辑器中）。",
            json!({
                "type": "object",
                "required": ["path"],
                "properties": {
                    "path": { "type": "string", "description": "谱面或工程文件绝对/相对路径" }
                }
            })
        ),
        tool(
            "save_project",
            "将当前编辑器工程保存为 .adrb 文件（含元数据、谱面、内嵌音频、内嵌封面与背景着色器）。",
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "可选保存路径；省略则覆盖当前 .adrb 路径" }
                }
            })
        ),
        tool(
            "get_project_summary",
            "获取当前工程的完整状态摘要（路径、脏状态、元数据含音频与封面、砖数、时长、检查点、乐段、音频/分轨与着色器状态）。",
            json!({ "type": "object", "properties": {} })
        ),
        tool(
            "update_project_metadata",
            "更新工程元数据（标题、音乐作者、谱师、难度、世界、简介、标签）并同步到编辑器。",
            json!({
                "type": "object",
                "properties": {
                    "title": { "type": "string" },
                    "artist": { "type": "string" },
                    "charter": { "type": "string" },
                    "difficulty": { "type": "string" },
                    "world": { "type": "string", "description": "所属世界 id（对应 worlds.py）" },
                    "description": { "type": "string" },
                    "tags": {
                        "type": "array",
                        "items": { "type": "string" }
                    }
                }
            })
        ),
        tool(
            "undo_redo",
            "在当前编辑历史中执行撤销或重做。",
            json!({
                "type": "object",
                "required": ["action"],
                "properties": {
                    "action": { "type": "string", "enum": ["undo", "redo"] },
                    "steps": { "type": "integer", "minimum": 1, "default": 1 }
                }
            })
        ),
        tool(
            "export_project",
            "导出当前工程为模组 .py 谱面、标准 .json 谱面或独立 GLSL 背景着色器 .h 文件。",
            json!({
                "type": "object",
                "required": ["format", "output_path"],
                "properties": {
                    "format": { "type": "string", "enum": ["py", "json", "shader_h"] },
                    "output_path": { "type": "string", "description": "目标输出文件路径" },
                    "audio_segments": { "type": "boolean", "description": "format=py 时是否自动生成 audio_segments 与 note_count" },
                    "song_id": { "type": "string", "description": "可选曲目 ID，用于生成 audio_segments 的音效 ID" }
                }
            })
        ),
        // 二、音频、分轨与节拍分析
        tool(
            "set_project_audio",
            "导入/替换或移除工程内嵌原曲音频（.ogg/.wav/.mp3/.flac），自动更新编辑器波形与播放轨。",
            json!({
                "type": "object",
                "required": ["action"],
                "properties": {
                    "action": { "type": "string", "enum": ["import", "remove"] },
                    "path": { "type": "string", "description": "action=import 时的音频文件路径" }
                }
            })
        ),
        tool(
            "set_project_cover",
            "导入/替换或移除工程内嵌选曲封面图片（.png），保存到 .adrb 工程并在构建时自动使用。",
            json!({
                "type": "object",
                "required": ["action"],
                "properties": {
                    "action": { "type": "string", "enum": ["import", "remove"] },
                    "path": { "type": "string", "description": "action=import 时的封面图片文件路径（.png）" }
                }
            })
        ),
        tool(
            "separate_audio_stems",
            "使用 Demucs (htdemucs_6s) 分离当前工程原曲的乐器分轨（或读取已有缓存），更新编辑器多轨波形并返回各分轨路径与统计信息。",
            json!({
                "type": "object",
                "properties": {}
            })
        ),
        tool(
            "get_waveform_slice",
            "按时间区间查询原曲或各分轨的降采样振幅峰值包络，用于对拍与采音。",
            json!({
                "type": "object",
                "required": ["start_sec", "end_sec"],
                "properties": {
                    "start_sec": { "type": "number", "minimum": 0.0 },
                    "end_sec": { "type": "number" },
                    "stems": { "type": "array", "items": { "type": "string" }, "description": "可选音轨名筛选" },
                    "bins": { "type": "integer", "minimum": 8, "maximum": 1000, "default": 120 }
                }
            })
        ),
        tool(
            "detect_audio_onsets",
            "在指定时间窗口内检测各分轨的瞬态能量起音/鼓点时间戳，辅助测定 BPM、Offset 与音符落点。",
            json!({
                "type": "object",
                "required": ["start_sec", "end_sec"],
                "properties": {
                    "start_sec": { "type": "number", "minimum": 0.0 },
                    "end_sec": { "type": "number" },
                    "stems": { "type": "array", "items": { "type": "string" } },
                    "threshold": { "type": "number", "description": "相对局部能量阈值（0.05~0.95），默认 0.22" },
                    "min_gap_ms": { "type": "number", "description": "相邻起音最小间隔（毫秒），默认 60" }
                }
            })
        ),
        // 三、全局设置
        tool(
            "get_settings",
            "读取当前谱面完整 settings 配置。",
            json!({ "type": "object", "properties": {} })
        ),
        tool(
            "update_settings",
            "按转换器 SETTING_FIELDS 白名单局部更新谱面 settings（BPM、offset、countdown、初始镜头、双端目标、stick_to_floors 等）并实时重编译。",
            json!({
                "type": "object",
                "required": ["patch"],
                "properties": {
                    "patch": { "type": "object", "description": "要合并的 settings 字段（支持蛇形或驼峰，值为 null 表示删除可选字段）" }
                }
            })
        ),
        // 四、轨道几何、乐段与采音标注
        tool(
            "query_tiles",
            "按砖号区间或时间区间查询编译后的轨道步骤（世界坐标 center、出段角度 direction、入段朝向 heading、中旋 midspin、进砖/落拍时刻、瞬时 BPM、事件摘要与采音注释）。",
            json!({
                "type": "object",
                "properties": {
                    "start_floor": { "type": "integer", "minimum": 0 },
                    "end_floor": { "type": "integer", "minimum": 0 },
                    "start_sec": { "type": "number" },
                    "end_sec": { "type": "number" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 500, "default": 200 }
                }
            })
        ),
        tool(
            "set_tile_angles",
            "批量修改指定砖号的出段角度（0~360 绝对角度或 999 中旋）并实时重编译刷新编辑器画面。",
            json!({
                "type": "object",
                "required": ["edits"],
                "properties": {
                    "edits": {
                        "type": "array",
                        "minItems": 1,
                        "items": {
                            "type": "object",
                            "required": ["floor", "angle"],
                            "properties": {
                                "floor": { "type": "integer", "minimum": 0 },
                                "angle": { "type": "number" }
                            }
                        }
                    }
                }
            })
        ),
        tool(
            "insert_tiles",
            "在指定位置插入或在轨道末尾追加一段角度数组，自动顺移后续 actions、sections、tiles 的砖号引用并重编译。",
            json!({
                "type": "object",
                "required": ["angles"],
                "properties": {
                    "at_floor": { "type": "integer", "minimum": 0, "description": "插入起始砖号；省略则追加到轨道末尾" },
                    "angles": { "type": "array", "minItems": 1, "items": { "type": "number" } },
                    "shift_events": { "type": "boolean", "default": true, "description": "是否同步顺移后续事件/乐段/注释的砖号" }
                }
            })
        ),
        tool(
            "delete_tiles",
            "删除指定砖区间 [start_floor, end_floor]（含首尾），并同步清理区间内事件及前移后续引用。",
            json!({
                "type": "object",
                "required": ["start_floor", "end_floor"],
                "properties": {
                    "start_floor": { "type": "integer", "minimum": 0 },
                    "end_floor": { "type": "integer", "minimum": 0 },
                    "shift_events": { "type": "boolean", "default": true }
                }
            })
        ),
        tool(
            "manage_sections",
            "读取、设置或删除乐段标记（sections）。",
            json!({
                "type": "object",
                "required": ["op"],
                "properties": {
                    "op": { "type": "string", "enum": ["list", "set", "remove"] },
                    "sections": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "required": ["floor"],
                            "properties": {
                                "floor": { "type": "integer", "minimum": 0 },
                                "name": { "type": "string" }
                            }
                        }
                    }
                }
            })
        ),
        tool(
            "set_tile_annotations",
            "批量写入指定地砖的采音说明（note）与乐器声部（instrument），实时显示在编辑器地砖检查器中。",
            json!({
                "type": "object",
                "required": ["annotations"],
                "properties": {
                    "annotations": {
                        "type": "array",
                        "minItems": 1,
                        "items": {
                            "type": "object",
                            "required": ["floor"],
                            "properties": {
                                "floor": { "type": "integer", "minimum": 0 },
                                "note": { "type": "string" },
                                "instrument": { "type": "string" }
                            }
                        }
                    }
                }
            })
        ),
        // 五、事件编排（仅支持 16 种转换器事件）
        tool(
            "query_actions",
            "按砖号区间、时间区间、事件类型或 event_tag 查询当前谱面事件，返回索引 id 与触发时刻。",
            json!({
                "type": "object",
                "properties": {
                    "start_floor": { "type": "integer", "minimum": 0 },
                    "end_floor": { "type": "integer", "minimum": 0 },
                    "start_sec": { "type": "number" },
                    "end_sec": { "type": "number" },
                    "event_types": { "type": "array", "items": { "type": "string", "enum": SUPPORTED_EVENT_TYPES } },
                    "event_tag": { "type": "string" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 500, "default": 200 }
                }
            })
        ),
        tool(
            "add_actions",
            "批量添加转换器支持的 16 种事件并重编译。终点砖允许轨道、镜头和屏幕特效事件。",
            json!({
                "type": "object",
                "required": ["actions"],
                "properties": {
                    "actions": {
                        "type": "array",
                        "minItems": 1,
                        "items": {
                            "type": "object",
                            "required": ["floor", "event_type"],
                            "properties": {
                                "floor": { "type": "integer", "minimum": 0 },
                                "event_type": { "type": "string", "enum": SUPPORTED_EVENT_TYPES }
                            },
                            "additionalProperties": true
                        }
                    }
                }
            })
        ),
        tool(
            "update_actions",
            "按 action id 批量局部更新已有事件字段（严格遵循转换器白名单校验）并重编译。",
            json!({
                "type": "object",
                "required": ["updates"],
                "properties": {
                    "updates": {
                        "type": "array",
                        "minItems": 1,
                        "items": {
                            "type": "object",
                            "required": ["id", "patch"],
                            "properties": {
                                "id": { "type": "integer", "minimum": 0 },
                                "patch": { "type": "object", "description": "局部字段补丁，值为 null 表示移除可选字段" }
                            }
                        }
                    }
                }
            })
        ),
        tool(
            "remove_actions",
            "按 action id 列表或条件筛选批量删除事件并重编译。",
            json!({
                "type": "object",
                "properties": {
                    "ids": { "type": "array", "items": { "type": "integer", "minimum": 0 } },
                    "start_floor": { "type": "integer", "minimum": 0 },
                    "end_floor": { "type": "integer", "minimum": 0 },
                    "event_types": { "type": "array", "items": { "type": "string", "enum": SUPPORTED_EVENT_TYPES } },
                    "event_tag": { "type": "string" }
                }
            })
        ),
        // 六、GLSL 背景着色器
        tool(
            "get_background_shader",
            "读取当前工程内嵌的 GLSL 背景着色器源码、识别到的入口函数名与编译状态。",
            json!({ "type": "object", "properties": {} })
        ),
        tool(
            "set_background_shader",
            "写入或清空工程的 GLSL 背景着色器代码，实时同步到编辑器并经真实 OpenGL 3.3 管线编译校验（失败返回报错行号与日志）。",
            json!({
                "type": "object",
                "required": ["source"],
                "properties": {
                    "source": { "type": ["string", "null"], "description": "GLSL 源码；传 null 或空字符串可恢复默认背景" }
                }
            })
        ),
        tool(
            "get_shader_template",
            "获取 ADRB 标准背景着色器模板与可用内置变量说明。",
            json!({ "type": "object", "properties": {} })
        ),
        // 七、编译校验、实时预览与视图控制
        tool(
            "validate_chart",
            "执行完整模组编译与规则审计：检查图集尺寸（512x4096 上限）、着色器限额、检查点数量（<=7）、单砖图标覆盖冲突、坐标范围（±2048）、轨道重叠及 MC 3D 镜头防晕阈值。",
            json!({
                "type": "object",
                "properties": {}
            })
        ),
        tool(
            "inspect_frame_state",
            "查询指定时刻或砖号的精确运行时状态（当前落砖、瞬时 BPM、双球锚点/轨道向量、街机镜头 focus/rotation/zoom 与生效中的后处理滤镜/Bloom 参数）。",
            json!({
                "type": "object",
                "properties": {
                    "time": { "type": "number", "minimum": 0.0 },
                    "floor": { "type": "integer", "minimum": 0 }
                }
            })
        ),
        tool(
            "render_preview_frames",
            "调用编辑器真实 OpenGL 离屏管线渲染单帧或多帧街机预览画面（含 GLSL 背景、轨道动效、双球、闪光、滤镜、Bloom），返回 PNG 图片并可选保存或拼接多宫格。",
            json!({
                "type": "object",
                "required": ["targets"],
                "properties": {
                    "targets": {
                        "type": "array",
                        "minItems": 1,
                        "maxItems": 16,
                        "items": {
                            "type": "object",
                            "properties": {
                                "time": { "type": "number", "minimum": 0.0 },
                                "floor": { "type": "integer", "minimum": 0 },
                                "free_camera": {
                                    "type": "object",
                                    "properties": {
                                        "center": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 },
                                        "rotation": { "type": "number" },
                                        "zoom": { "type": "number" }
                                    }
                                }
                            }
                        }
                    },
                    "width": { "type": "integer", "minimum": 120, "maximum": 1440, "default": 600 },
                    "height": { "type": "integer", "minimum": 80, "maximum": 960, "default": 400 },
                    "grid": { "type": "boolean", "default": false, "description": "多帧时是否拼接为一张多宫格预览图返回" },
                    "output_path": { "type": "string", "description": "可选输出 PNG 路径（单帧或 grid=true 时保存该文件）" }
                }
            })
        ),
        tool(
            "control_editor_view",
            "实时控制正在运行的 ADRB Editor 界面视角与播放状态（跳砖/跳时间、播放暂停、倍速、切换谱面/JSON/着色器视图、切换谱面镜头或砖号显示），方便用户实时观看。",
            json!({
                "type": "object",
                "properties": {
                    "floor": { "type": "integer", "minimum": 0 },
                    "time": { "type": "number", "minimum": 0.0 },
                    "playing": { "type": "boolean" },
                    "speed": { "type": "integer", "minimum": 0, "maximum": 100 },
                    "viewport": { "type": "string", "enum": ["chart", "chart_data", "shader"] },
                    "preview_camera": { "type": "boolean" },
                    "show_tile_numbers": { "type": "boolean" }
                }
            })
        ),
    ])
}

/// 返回全部 3 个只读 MCP Resources 定义。
pub fn resource_definitions() -> Value {
    json!([
        {
            "uri": "adrb://schema/events",
            "name": "ADRB 支持事件与设置字段清单",
            "description": "当前转换器支持的 16 种事件与 settings 字段白名单（含蛇形/驼峰对应）。",
            "mimeType": "application/json"
        },
        {
            "uri": "adrb://schema/enums",
            "name": "ADRB 谱面合法枚举表",
            "description": "DOTween 缓动、21 种 SetFilter 滤镜、镜头参照系、双端目标与轨道动画枚举。",
            "mimeType": "application/json"
        },
        {
            "uri": "adrb://project/current",
            "name": "当前打开工程状态摘要",
            "description": "实时读取 ADRB Editor 当前会话的工程元数据、轨道统计、检查点与着色器状态。",
            "mimeType": "application/json"
        }
    ])
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{normalize_action, normalize_settings_patch, tool_definitions};

    #[test]
    fn rejects_filtered_trigger_events_and_accepts_supported_events() {
        for forbidden in ["RepeatEvents", "SetConditionalEvents", "SetInputEvent"] {
            let err = normalize_action(&json!({ "floor": 0, "event_type": forbidden }), 10)
                .unwrap_err();
            assert!(err.contains("不支持的事件类型"));
        }

        let speed = normalize_action(
            &json!({
                "floor": 2,
                "eventType": "SetSpeed",
                "speedType": "Bpm",
                "beatsPerMinute": 180,
                "angleOffset": 90
            }),
            10,
        )
        .unwrap();
        assert_eq!(speed["speed_type"], json!("bpm"));
        assert_eq!(speed["beats_per_minute"], json!(180.0));
        assert_eq!(speed["angle_offset"], json!(90));

        let cam = normalize_action(
            &json!({
                "floor": 3,
                "event_type": "MoveCamera",
                "duration": 2,
                "relativeTo": "Player",
                "playerRoll": 8.0,
                "ease": "OutCubic"
            }),
            10,
        )
        .unwrap();
        assert_eq!(cam["relative_to"], json!("Player"));
        assert_eq!(cam["player_roll"], json!(8.0));

        let bad_filter = normalize_action(
            &json!({ "floor": 1, "event_type": "SetFilter", "filter": "NotAFilter" }),
            10,
        )
        .unwrap_err();
        assert!(bad_filter.contains("不支持的滤镜"));
    }

    #[test]
    fn normalizes_settings_and_validates_tool_count() {
        let patch = normalize_settings_patch(
            json!({
                "bpm": 145,
                "countdownTicks": 4,
                "cameraRotationTarget": "Both",
                "stickToFloors": "Enabled"
            })
            .as_object()
            .unwrap(),
        )
        .unwrap();
        assert_eq!(patch["countdown_ticks"], json!(4));
        assert_eq!(patch["camera_rotation_target"], json!("Both"));
        assert_eq!(patch["stick_to_floors"], json!(true));
        assert_eq!(tool_definitions().as_array().unwrap().len(), 31);
    }
}
