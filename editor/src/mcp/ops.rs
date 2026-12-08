use std::{
    collections::{BTreeMap, HashMap, HashSet},
    io::Cursor,
};

use image::{ImageFormat, Rgba, RgbaImage};
use serde_json::{Map, Value, json};

use crate::{
    audio::{PEAKS_PER_SECOND, Track},
    chart::Chart,
    preview::AtlasStats,
};

use super::schema::{normalize_action, normalize_settings_patch};

pub fn apply_settings_patch(source: &Value, patch: &Map<String, Value>) -> Result<Value, String> {
    let normalized = normalize_settings_patch(patch)?;
    let mut next = source.clone();
    let settings = next
        .get_mut("settings")
        .and_then(Value::as_object_mut)
        .ok_or("当前谱面缺少有效的 settings 对象")?;
    for (key, value) in normalized {
        if value.is_null() {
            settings.remove(&key);
        } else {
            settings.insert(key, value);
        }
    }
    Ok(next)
}

pub fn set_tile_angles(source: &Value, edits: &[(usize, f64)]) -> Result<Value, String> {
    let mut next = source.clone();
    let angles = next
        .get_mut("angle_data")
        .and_then(Value::as_array_mut)
        .ok_or("当前谱面缺少 angle_data 数组")?;
    let count = angles.len();
    for &(floor, angle) in edits {
        if !angle.is_finite() {
            return Err(format!("第 {floor} 砖角度必须为有限数值"));
        }
        if floor >= count {
            return Err(format!(
                "第 {floor} 砖超出可编辑范围（angle_data 长度 {count}，索引 0..{count}）"
            ));
        }
        angles[floor] = json!(angle);
    }
    if let Some(tiles) = next.get_mut("tiles").and_then(Value::as_array_mut) {
        let edit_map: HashMap<usize, f64> = edits.iter().copied().collect();
        for (index, tile) in tiles.iter_mut().enumerate() {
            let floor = tile
                .get("floor")
                .and_then(Value::as_u64)
                .unwrap_or(index as u64) as usize;
            if let Some(&angle) = edit_map.get(&floor)
                && let Some(obj) = tile.as_object_mut()
                && obj.contains_key("angle")
            {
                obj.insert("angle".into(), json!(angle));
            }
        }
    }
    Ok(next)
}

pub fn insert_tiles(
    source: &Value,
    at_floor: Option<usize>,
    new_angles: &[f64],
    shift_events: bool,
) -> Result<(Value, usize), String> {
    if new_angles.is_empty() {
        return Err("angles 不能为空".into());
    }
    for (idx, &angle) in new_angles.iter().enumerate() {
        if !angle.is_finite() {
            return Err(format!("angles[{idx}] 必须为有限数值"));
        }
    }
    let mut next = source.clone();
    let angles = next
        .get_mut("angle_data")
        .and_then(Value::as_array_mut)
        .ok_or("当前谱面缺少 angle_data 数组")?;
    let old_len = angles.len();
    let insert_at = at_floor.unwrap_or(old_len);
    if insert_at > old_len {
        return Err(format!(
            "插入位置 at_floor={insert_at} 超出允许范围（0..={old_len}）"
        ));
    }
    let delta = new_angles.len();
    let inserted: Vec<Value> = new_angles.iter().map(|&a| json!(a)).collect();
    angles.splice(insert_at..insert_at, inserted);

    if shift_events && insert_at < old_len {
        shift_floor_references(&mut next, insert_at, delta as isize, None);
    }
    Ok((next, insert_at))
}

pub fn delete_tiles(
    source: &Value,
    start_floor: usize,
    end_floor: usize,
    shift_events: bool,
) -> Result<(Value, usize), String> {
    if start_floor > end_floor {
        return Err("start_floor 不能大于 end_floor".into());
    }
    let mut next = source.clone();
    let angles = next
        .get_mut("angle_data")
        .and_then(Value::as_array_mut)
        .ok_or("当前谱面缺少 angle_data 数组")?;
    let old_len = angles.len();
    if end_floor >= old_len {
        return Err(format!(
            "end_floor={end_floor} 超出 angle_data 范围（0..{old_len}）"
        ));
    }
    let removed_count = end_floor - start_floor + 1;
    if removed_count >= old_len {
        return Err("轨道至少需要保留 1 个出段角度（angle_data 不可为空）".into());
    }
    angles.drain(start_floor..=end_floor);

    if shift_events {
        shift_floor_references(
            &mut next,
            end_floor + 1,
            -(removed_count as isize),
            Some((start_floor, end_floor)),
        );
    }
    Ok((next, removed_count))
}

fn shift_floor_references(
    source: &mut Value,
    threshold: usize,
    delta: isize,
    remove_range: Option<(usize, usize)>,
) {
    if let Some(actions) = source.get_mut("actions").and_then(Value::as_array_mut) {
        let mut kept = Vec::with_capacity(actions.len());
        for mut action in actions.drain(..) {
            let Some(map) = action.as_object_mut() else {
                kept.push(action);
                continue;
            };
            let Some(floor) = map.get("floor").and_then(Value::as_u64).map(|f| f as usize) else {
                kept.push(action);
                continue;
            };
            if let Some((rs, re)) = remove_range
                && (rs..=re).contains(&floor)
            {
                continue;
            }
            if floor >= threshold {
                let new_floor = floor.saturating_add_signed(delta);
                map.insert("floor".into(), json!(new_floor));
            }
            for key in ["start_tile", "end_tile", "relative_to", "target_tile"] {
                if let Some(arr) = map.get_mut(key).and_then(Value::as_array_mut)
                    && arr.len() == 2
                    && arr[1].as_str() == Some("Start")
                    && let Some(offset) = arr[0].as_i64()
                    && offset >= threshold as i64
                {
                    arr[0] = json!((offset + delta as i64).max(0));
                }
            }
            kept.push(action);
        }
        *actions = kept;
    }

    if let Some(sections) = source.get_mut("sections").and_then(Value::as_array_mut) {
        let mut kept = Vec::with_capacity(sections.len());
        for mut marker in sections.drain(..) {
            let Some(floor) = marker.get("floor").and_then(Value::as_u64).map(|f| f as usize)
            else {
                continue;
            };
            if let Some((rs, re)) = remove_range
                && (rs..=re).contains(&floor)
            {
                continue;
            }
            if floor >= threshold
                && let Some(obj) = marker.as_object_mut()
            {
                obj.insert("floor".into(), json!(floor.saturating_add_signed(delta)));
            }
            kept.push(marker);
        }
        *sections = kept;
    }

    if let Some(tiles) = source.get_mut("tiles").and_then(Value::as_array_mut) {
        let mut kept = Vec::with_capacity(tiles.len());
        for mut tile in tiles.drain(..) {
            let Some(floor) = tile.get("floor").and_then(Value::as_u64).map(|f| f as usize) else {
                continue;
            };
            if let Some((rs, re)) = remove_range
                && (rs..=re).contains(&floor)
            {
                continue;
            }
            if floor >= threshold
                && let Some(obj) = tile.as_object_mut()
            {
                obj.insert("floor".into(), json!(floor.saturating_add_signed(delta)));
            }
            kept.push(tile);
        }
        *tiles = kept;
    }
}

pub fn manage_sections(
    source: &Value,
    max_floor: usize,
    op: &str,
    entries: &[(usize, Option<String>)],
) -> Result<(Value, Vec<Value>), String> {
    let mut map = BTreeMap::<usize, String>::new();
    if let Some(existing) = source.get("sections").and_then(Value::as_array) {
        for item in existing {
            if let (Some(floor), Some(name)) = (
                item.get("floor").and_then(Value::as_u64),
                item.get("name").and_then(Value::as_str),
            ) {
                let trimmed = name.trim();
                if !trimmed.is_empty() {
                    map.insert(floor as usize, trimmed.to_owned());
                }
            }
        }
    }

    match op {
        "list" => {}
        "set" => {
            for (floor, name) in entries {
                if *floor > max_floor {
                    return Err(format!("乐段 floor={floor} 超出轨道范围（0..={max_floor}）"));
                }
                let text = name
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| format!("乐段 floor={floor} 缺少非空 name"))?;
                map.insert(*floor, text.to_owned());
            }
        }
        "remove" => {
            for (floor, _) in entries {
                map.remove(floor);
            }
        }
        other => return Err(format!("不支持的 manage_sections.op：{other}")),
    }

    let list: Vec<Value> = map
        .into_iter()
        .map(|(floor, name)| json!({ "floor": floor, "name": name }))
        .collect();

    let mut next = source.clone();
    if let Some(obj) = next.as_object_mut() {
        if list.is_empty() {
            obj.remove("sections");
        } else {
            obj.insert("sections".into(), Value::Array(list.clone()));
        }
    }
    Ok((next, list))
}

pub fn set_tile_annotations(
    source: &Value,
    max_floor: usize,
    annotations: &[(usize, Option<String>, Option<String>)],
) -> Result<Value, String> {
    let mut map = BTreeMap::<usize, Map<String, Value>>::new();
    if let Some(existing) = source.get("tiles").and_then(Value::as_array) {
        for (index, item) in existing.iter().enumerate() {
            if let Some(obj) = item.as_object() {
                let floor = obj
                    .get("floor")
                    .and_then(Value::as_u64)
                    .unwrap_or(index as u64) as usize;
                let mut cloned = obj.clone();
                cloned.insert("floor".into(), json!(floor));
                map.insert(floor, cloned);
            }
        }
    }

    for (floor, note, instrument) in annotations {
        if *floor > max_floor {
            return Err(format!("砖注释 floor={floor} 超出轨道范围（0..={max_floor}）"));
        }
        let entry = map.entry(*floor).or_insert_with(|| {
            let mut m = Map::new();
            m.insert("floor".into(), json!(floor));
            m
        });
        if let Some(note) = note {
            if note.trim().is_empty() {
                entry.remove("note");
            } else {
                entry.insert("note".into(), json!(note.trim()));
            }
        }
        if let Some(instrument) = instrument {
            if instrument.trim().is_empty() {
                entry.remove("instrument");
            } else {
                entry.insert("instrument".into(), json!(instrument.trim()));
            }
        }
        let has_note = entry
            .get("note")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.is_empty());
        let has_inst = entry
            .get("instrument")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.is_empty());
        if !has_note && !has_inst && entry.len() <= 1 {
            map.remove(floor);
        }
    }

    let list: Vec<Value> = map.into_values().map(Value::Object).collect();
    let mut next = source.clone();
    if let Some(obj) = next.as_object_mut() {
        if list.is_empty() {
            obj.remove("tiles");
        } else {
            obj.insert("tiles".into(), Value::Array(list));
        }
    }
    Ok(next)
}

pub fn query_tiles(
    chart: &Chart,
    start_floor: Option<usize>,
    end_floor: Option<usize>,
    start_sec: Option<f64>,
    end_sec: Option<f64>,
    limit: usize,
) -> Value {
    let total = chart.steps.len();
    let angles = chart
        .source
        .get("angle_data")
        .and_then(Value::as_array);
    let mut items = Vec::new();
    let mut truncated = false;

    for (floor, step) in chart.steps.iter().enumerate() {
        if let Some(sf) = start_floor
            && floor < sf
        {
            continue;
        }
        if let Some(ef) = end_floor
            && floor > ef
        {
            continue;
        }
        if let Some(ss) = start_sec
            && step.end < ss
        {
            continue;
        }
        if let Some(es) = end_sec
            && step.time > es
        {
            continue;
        }
        if items.len() >= limit {
            truncated = true;
            break;
        }
        let raw_angle = angles.and_then(|a| a.get(floor)).and_then(Value::as_f64);
        let (note, instrument) = chart.details(floor);
        let duration = (step.end - step.time).max(0.0);
        items.push(json!({
            "floor": floor,
            "angle": raw_angle,
            "direction": step.direction,
            "heading": step.heading,
            "midspin": step.midspin,
            "center": [step.center[0], step.center[1]],
            "time": round4(step.time),
            "end": round4(step.end),
            "duration": round4(duration),
            "kind": step.kind,
            "note": if note == "—" { Value::Null } else { json!(note) },
            "instrument": if instrument == "—" { Value::Null } else { json!(instrument) },
        }));
    }

    json!({
        "total_tiles": total,
        "returned": items.len(),
        "truncated": truncated,
        "tiles": items,
    })
}

pub fn query_actions(
    chart: &Chart,
    start_floor: Option<usize>,
    end_floor: Option<usize>,
    start_sec: Option<f64>,
    end_sec: Option<f64>,
    event_types: Option<&[String]>,
    event_tag: Option<&str>,
    limit: usize,
) -> Value {
    let actions = chart
        .source
        .get("actions")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let mut items = Vec::new();
    let mut truncated = false;

    for (id, action) in actions.iter().enumerate() {
        let floor = action
            .get("floor")
            .and_then(Value::as_u64)
            .unwrap_or(0) as usize;
        let kind = action
            .get("event_type")
            .and_then(Value::as_str)
            .unwrap_or("");
        let trigger_time = chart
            .steps
            .get(floor)
            .map(|step| step.time)
            .unwrap_or(0.0);

        if let Some(sf) = start_floor
            && floor < sf
        {
            continue;
        }
        if let Some(ef) = end_floor
            && floor > ef
        {
            continue;
        }
        if let Some(ss) = start_sec
            && trigger_time < ss
        {
            continue;
        }
        if let Some(es) = end_sec
            && trigger_time > es
        {
            continue;
        }
        if let Some(types) = event_types
            && !types.is_empty()
            && !types.iter().any(|t| t == kind)
        {
            continue;
        }
        if let Some(tag) = event_tag {
            let actual = action
                .get("event_tag")
                .and_then(Value::as_str)
                .unwrap_or("");
            if !actual.split_whitespace().any(|t| t == tag) && actual != tag {
                continue;
            }
        }
        if items.len() >= limit {
            truncated = true;
            break;
        }
        items.push(json!({
            "id": id,
            "trigger_time": round4(trigger_time),
            "action": action,
        }));
    }

    json!({
        "total_actions": actions.len(),
        "returned": items.len(),
        "truncated": truncated,
        "actions": items,
    })
}

pub fn add_actions(
    source: &Value,
    max_floor: usize,
    raw_actions: &[Value],
) -> Result<(Value, Vec<usize>), String> {
    if raw_actions.is_empty() {
        return Err("actions 不能为空".into());
    }
    let mut normalized = Vec::with_capacity(raw_actions.len());
    for (index, item) in raw_actions.iter().enumerate() {
        let action = normalize_action(item, max_floor)
            .map_err(|err| format!("actions[{index}] 校验失败：{err}"))?;
        normalized.push(Value::Object(action));
    }

    let mut next = source.clone();
    let list = next
        .get_mut("actions")
        .and_then(Value::as_array_mut)
        .ok_or("当前谱面缺少 actions 数组")?;
    let start_id = list.len();
    let count = normalized.len();
    list.extend(normalized);
    let ids: Vec<usize> = (start_id..start_id + count).collect();
    Ok((next, ids))
}

pub fn update_actions(
    source: &Value,
    max_floor: usize,
    updates: &[(usize, Map<String, Value>)],
) -> Result<Value, String> {
    if updates.is_empty() {
        return Err("updates 不能为空".into());
    }
    let mut next = source.clone();
    let list = next
        .get_mut("actions")
        .and_then(Value::as_array_mut)
        .ok_or("当前谱面缺少 actions 数组")?;

    for (id, patch) in updates {
        let existing = list
            .get(*id)
            .and_then(Value::as_object)
            .ok_or_else(|| format!("未找到 action id={id}（共 {} 条事件）", list.len()))?;
        let mut merged = existing.clone();
        for (key, value) in patch {
            if value.is_null() {
                merged.remove(key);
            } else {
                merged.insert(key.clone(), value.clone());
            }
        }
        let validated = normalize_action(&Value::Object(merged), max_floor)
            .map_err(|err| format!("更新 action id={id} 失败：{err}"))?;
        list[*id] = Value::Object(validated);
    }
    Ok(next)
}

pub fn remove_actions(
    source: &Value,
    ids: Option<&[usize]>,
    start_floor: Option<usize>,
    end_floor: Option<usize>,
    event_types: Option<&[String]>,
    event_tag: Option<&str>,
) -> Result<(Value, usize), String> {
    let has_filter = ids.is_some()
        || start_floor.is_some()
        || end_floor.is_some()
        || event_types.is_some_and(|t| !t.is_empty())
        || event_tag.is_some();
    if !has_filter {
        return Err("请至少提供 ids 或一个筛选条件（start_floor/end_floor/event_types/event_tag）".into());
    }

    let id_set: Option<HashSet<usize>> = ids.map(|list| list.iter().copied().collect());
    let mut next = source.clone();
    let list = next
        .get_mut("actions")
        .and_then(Value::as_array_mut)
        .ok_or("当前谱面缺少 actions 数组")?;

    let mut kept = Vec::with_capacity(list.len());
    let mut removed = 0usize;
    for (index, action) in list.drain(..).enumerate() {
        let matched = if let Some(set) = &id_set {
            set.contains(&index)
        } else {
            let floor = action
                .get("floor")
                .and_then(Value::as_u64)
                .unwrap_or(0) as usize;
            let kind = action
                .get("event_type")
                .and_then(Value::as_str)
                .unwrap_or("");
            let tag = action
                .get("event_tag")
                .and_then(Value::as_str)
                .unwrap_or("");
            start_floor.is_none_or(|sf| floor >= sf)
                && end_floor.is_none_or(|ef| floor <= ef)
                && event_types
                    .filter(|types| !types.is_empty())
                    .is_none_or(|types| types.iter().any(|t| t == kind))
                && event_tag.is_none_or(|needle| {
                    tag == needle || tag.split_whitespace().any(|token| token == needle)
                })
        };
        if matched {
            removed += 1;
        } else {
            kept.push(action);
        }
    }
    *list = kept;
    Ok((next, removed))
}

pub fn waveform_slice(
    tracks: &[Track],
    start_sec: f64,
    end_sec: f64,
    stems: Option<&[String]>,
    bins: usize,
) -> Result<Value, String> {
    if tracks.is_empty() {
        return Err("当前工程尚未导入音频".into());
    }
    if !start_sec.is_finite() || !end_sec.is_finite() || end_sec <= start_sec {
        return Err("end_sec 必须大于 start_sec".into());
    }
    let bins = bins.clamp(8, 1000);
    let step = (end_sec - start_sec) / bins as f64;
    let mut result_tracks = Vec::new();

    for track in tracks {
        if let Some(filter) = stems
            && !filter.is_empty()
            && !filter.iter().any(|name| name.eq_ignore_ascii_case(&track.name))
        {
            continue;
        }
        let mut values = Vec::with_capacity(bins);
        for index in 0..bins {
            let t0 = start_sec + index as f64 * step;
            let peak = track.peak(t0, step).unwrap_or(0.0);
            values.push(round4(f64::from(peak)));
        }
        result_tracks.push(json!({
            "name": track.name,
            "duration": round4(track.duration),
            "peaks": values,
        }));
    }

    Ok(json!({
        "start_sec": round4(start_sec),
        "end_sec": round4(end_sec),
        "bins": bins,
        "bin_duration_sec": round4(step),
        "tracks": result_tracks,
    }))
}

pub fn detect_onsets(
    tracks: &[Track],
    start_sec: f64,
    end_sec: f64,
    stems: Option<&[String]>,
    threshold: f32,
    min_gap_ms: f64,
) -> Result<Value, String> {
    if tracks.is_empty() {
        return Err("当前工程尚未导入音频".into());
    }
    if !start_sec.is_finite() || !end_sec.is_finite() || end_sec <= start_sec {
        return Err("end_sec 必须大于 start_sec".into());
    }
    let threshold = threshold.clamp(0.03, 0.95);
    let min_gap_bins = ((min_gap_ms.max(20.0) / 1000.0) * PEAKS_PER_SECOND as f64).round() as usize;
    let min_gap_bins = min_gap_bins.max(2);

    let mut out = Vec::new();
    for track in tracks {
        if let Some(filter) = stems
            && !filter.is_empty()
            && !filter.iter().any(|name| name.eq_ignore_ascii_case(&track.name))
        {
            continue;
        }
        let peaks = track.peaks();
        let i_start = ((start_sec.max(0.0) * PEAKS_PER_SECOND as f64).floor() as usize)
            .min(peaks.len());
        let i_end = ((end_sec.max(0.0) * PEAKS_PER_SECOND as f64).ceil() as usize)
            .min(peaks.len());
        let mut onsets = Vec::new();
        let mut last_hit: Option<usize> = None;

        for i in i_start..i_end {
            let current = peaks[i];
            if current < threshold {
                continue;
            }
            let prev = if i > 0 { peaks[i - 1] } else { 0.0 };
            let next = if i + 1 < peaks.len() { peaks[i + 1] } else { 0.0 };
            // 局部极大值且存在明显上升沿，避免长音平台重复触发。
            let prev_window_start = i.saturating_sub(4);
            let local_base = peaks[prev_window_start..i]
                .iter()
                .copied()
                .fold(0.0_f32, f32::min);
            let rise = current - local_base;
            if current >= prev && current >= next && rise >= threshold * 0.45 {
                if last_hit.is_none_or(|prev_idx| i >= prev_idx + min_gap_bins) {
                    last_hit = Some(i);
                    onsets.push(json!({
                        "time": round4(i as f64 / PEAKS_PER_SECOND as f64),
                        "strength": round4(f64::from(current)),
                    }));
                }
            }
        }
        out.push(json!({
            "name": track.name,
            "count": onsets.len(),
            "onsets": onsets,
        }));
    }

    Ok(json!({
        "start_sec": round4(start_sec),
        "end_sec": round4(end_sec),
        "threshold": round4(f64::from(threshold)),
        "min_gap_ms": min_gap_ms,
        "tracks": out,
    }))
}

pub fn audit_chart(chart: &Chart, atlas_stats: Option<AtlasStats>) -> Value {
    let mut errors = Vec::<String>::new();
    let mut warnings = Vec::<String>::new();

    // 1. 图集尺寸与着色器预算检查
    if let Some(stats) = atlas_stats {
        if stats.size[0] > 512 || stats.size[1] > 4096 {
            errors.push(format!(
                "全轨道图集尺寸 {}×{} 超出 512×4096 上限",
                stats.size[0], stats.size[1]
            ));
        } else if stats.size[1] > 3200 {
            warnings.push(format!(
                "全轨道图集高度已达 {}（上限 4096），建议精简超大范围 MoveTrack",
                stats.size[1]
            ));
        }
        if stats.cell_tiles > 48 {
            warnings.push(format!(
                "单网格最大重叠砖数 TRACK_CELL_TILES={} 较高，可能影响着色器帧率",
                stats.cell_tiles
            ));
        }
    }

    // 2. 坐标边界与大段重叠检查
    let mut out_of_bounds = 0usize;
    let mut cell_counts = HashMap::<(i32, i32), usize>::new();
    for step in chart.steps.iter() {
        let [x, y] = step.center;
        if x.abs() > 2048.0 || y.abs() > 2048.0 {
            out_of_bounds += 1;
        }
        let cell = (x.round() as i32, y.round() as i32);
        *cell_counts.entry(cell).or_insert(0) += 1;
    }
    if out_of_bounds > 0 {
        errors.push(format!(
            "存在 {out_of_bounds} 块地砖世界坐标超出 ±2048 砖距限制"
        ));
    }
    let heavy_overlaps = cell_counts.values().filter(|&&count| count >= 6).count();
    if heavy_overlaps > 0 {
        warnings.push(format!(
            "检测到 {heavy_overlaps} 处网格单元堆叠了 6 块以上地砖，可能造成读谱遮挡"
        ));
    }

    // 3. 事件静态规则检查
    let mut checkpoint_count = 0usize;
    let mut icon_events_by_floor = BTreeMap::<usize, Vec<&'static str>>::new();
    let mut player_roll_warnings = 0usize;
    let mut player_fov_warnings = 0usize;

    if let Some(actions) = chart.source.get("actions").and_then(Value::as_array) {
        for action in actions {
            let floor = action.get("floor").and_then(Value::as_u64).unwrap_or(0) as usize;
            let kind = action.get("event_type").and_then(Value::as_str).unwrap_or("");
            match kind {
                "Checkpoint" => {
                    checkpoint_count += 1;
                    icon_events_by_floor.entry(floor).or_default().push("Checkpoint");
                }
                "SetSpeed" => {
                    icon_events_by_floor.entry(floor).or_default().push("SetSpeed");
                }
                "Twirl" => {
                    icon_events_by_floor.entry(floor).or_default().push("Twirl");
                }
                "Pause" => {
                    icon_events_by_floor.entry(floor).or_default().push("Pause");
                }
                "MoveCamera" => {
                    if let Some(roll) = action.get("player_roll").and_then(Value::as_f64)
                        && roll.abs() > 35.0
                    {
                        player_roll_warnings += 1;
                    }
                    if let Some(fov) = action.get("player_fov_offset").and_then(Value::as_f64)
                        && fov.abs() > 25.0
                    {
                        player_fov_warnings += 1;
                    }
                }
                _ => {}
            }
        }
    }

    if checkpoint_count > 7 {
        warnings.push(format!(
            "非初始检查点共 {checkpoint_count} 个（带恢复分支时上限为 7 个）"
        ));
    }

    let mut icon_conflicts = Vec::new();
    for (floor, kinds) in icon_events_by_floor {
        let mut unique = Vec::new();
        for kind in kinds {
            if !unique.contains(&kind) {
                unique.push(kind);
            }
        }
        if unique.len() > 1 && unique.contains(&"Twirl") {
            icon_conflicts.push(format!("第 {floor} 砖同时存在 {}", unique.join(" + ")));
        }
    }
    if !icon_conflicts.is_empty() {
        warnings.push(format!(
            "单砖单图标覆盖风险（优先级 Checkpoint > Speed > Twirl > Pause，Twirl 图标会被吞掉）：{}",
            icon_conflicts.into_iter().take(8).collect::<Vec<_>>().join("；")
        ));
    }
    if player_roll_warnings > 0 {
        warnings.push(format!(
            "有 {player_roll_warnings} 条 MoveCamera 的 |player_roll| > 35°，在 Minecraft 第一人称下易致眩晕"
        ));
    }
    if player_fov_warnings > 0 {
        warnings.push(format!(
            "有 {player_fov_warnings} 条 MoveCamera 的 |player_fov_offset| > 25°，请注意 3D 视野畸变"
        ));
    }

    json!({
        "valid": errors.is_empty(),
        "tile_count": chart.steps.len(),
        "duration": round4(chart.duration),
        "checkpoint_count": checkpoint_count,
        "atlas": atlas_stats,
        "errors": errors,
        "warnings": warnings,
    })
}

pub fn compose_grid(images: &[RgbaImage]) -> Result<RgbaImage, String> {
    if images.is_empty() {
        return Err("没有可拼接的帧图像".into());
    }
    if images.len() == 1 {
        return Ok(images[0].clone());
    }
    let cell_w = images[0].width();
    let cell_h = images[0].height();
    let cols = (images.len() as f64).sqrt().ceil() as u32;
    let rows = ((images.len() as u32) + cols - 1) / cols;
    let gap = 4u32;
    let width = cols * cell_w + (cols - 1) * gap;
    let height = rows * cell_h + (rows - 1) * gap;
    let mut canvas = RgbaImage::from_pixel(width, height, Rgba([12, 14, 18, 255]));
    for (idx, frame) in images.iter().enumerate() {
        let col = (idx as u32) % cols;
        let row = (idx as u32) / cols;
        let ox = col * (cell_w + gap);
        let oy = row * (cell_h + gap);
        let copy_w = frame.width().min(cell_w);
        let copy_h = frame.height().min(cell_h);
        for y in 0..copy_h {
            for x in 0..copy_w {
                canvas.put_pixel(ox + x, oy + y, *frame.get_pixel(x, y));
            }
        }
    }
    Ok(canvas)
}

pub fn encode_png(image: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut bytes = Cursor::new(Vec::new());
    image
        .write_to(&mut bytes, ImageFormat::Png)
        .map_err(|error| format!("编码 PNG 失败 · {error}"))?;
    Ok(bytes.into_inner())
}

pub fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0];
        let b1 = chunk.get(1).copied().unwrap_or(0);
        let b2 = chunk.get(2).copied().unwrap_or(0);
        out.push(TABLE[(b0 >> 2) as usize] as char);
        out.push(TABLE[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(b2 & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub fn round4(value: f64) -> f64 {
    (value * 10_000.0).round() / 10_000.0
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{
        add_actions, delete_tiles, encode_base64, insert_tiles, manage_sections, remove_actions,
        set_tile_angles, set_tile_annotations, update_actions,
    };

    #[test]
    fn insert_and_delete_tiles_shift_actions_sections_and_annotations() {
        let base = json!({
            "angle_data": [0.0, 0.0, 90.0, 180.0],
            "settings": { "bpm": 120.0, "song_filename": "", "tile_shape": "Long" },
            "actions": [
                { "floor": 1, "event_type": "Twirl" },
                { "floor": 3, "event_type": "MoveTrack", "start_tile": [2, "Start"], "end_tile": [3, "Start"] }
            ],
            "sections": [{ "floor": 2, "name": "Drop" }],
            "tiles": [{ "floor": 3, "note": "C5", "instrument": "Piano" }]
        });

        let (inserted, pos) = insert_tiles(&base, Some(2), &[45.0, 45.0], true).unwrap();
        assert_eq!(pos, 2);
        assert_eq!(inserted["angle_data"].as_array().unwrap().len(), 6);
        assert_eq!(inserted["actions"][0]["floor"], json!(1));
        assert_eq!(inserted["actions"][1]["floor"], json!(5));
        assert_eq!(inserted["actions"][1]["start_tile"], json!([4, "Start"]));
        assert_eq!(inserted["sections"][0]["floor"], json!(4));
        assert_eq!(inserted["tiles"][0]["floor"], json!(5));

        let (deleted, count) = delete_tiles(&inserted, 2, 3, true).unwrap();
        assert_eq!(count, 2);
        assert_eq!(deleted["angle_data"].as_array().unwrap().len(), 4);
        assert_eq!(deleted["actions"][1]["floor"], json!(3));
        assert_eq!(deleted["actions"][1]["start_tile"], json!([2, "Start"]));
        assert_eq!(deleted["sections"][0]["floor"], json!(2));
        assert_eq!(deleted["tiles"][0]["floor"], json!(3));
    }

    #[test]
    fn crud_actions_sections_angles_and_base64() {
        let base = json!({
            "angle_data": [0.0, 0.0, 0.0],
            "settings": { "bpm": 120.0, "song_filename": "", "tile_shape": "Long" },
            "actions": []
        });
        let angled = set_tile_angles(&base, &[(1, 90.0), (2, 999.0)]).unwrap();
        assert_eq!(angled["angle_data"], json!([0.0, 90.0, 999.0]));

        let (with_actions, ids) = add_actions(
            &angled,
            3,
            &[
                json!({ "floor": 1, "event_type": "Twirl" }),
                json!({ "floor": 2, "event_type": "Flash", "plane": "Foreground", "duration": 1.0 }),
            ],
        )
        .unwrap();
        assert_eq!(ids, vec![0, 1]);

        let updated = update_actions(
            &with_actions,
            3,
            &[(1, json!({ "end_opacity": 0, "start_opacity": 80 }).as_object().unwrap().clone())],
        )
        .unwrap();
        assert_eq!(updated["actions"][1]["start_opacity"], json!(80));

        let (after_rm, removed) = remove_actions(&updated, Some(&[0]), None, None, None, None).unwrap();
        assert_eq!(removed, 1);
        assert_eq!(after_rm["actions"].as_array().unwrap().len(), 1);

        let (with_sec, list) = manage_sections(&after_rm, 3, "set", &[(1, Some("Intro".into()))]).unwrap();
        assert_eq!(list.len(), 1);

        let with_notes = set_tile_annotations(
            &with_sec,
            3,
            &[(1, Some("Kick".into()), Some("Drums".into()))],
        )
        .unwrap();
        assert_eq!(with_notes["tiles"][0]["note"], json!("Kick"));
        assert_eq!(encode_base64(b"ADRB"), "QURSQg==");
    }
}
