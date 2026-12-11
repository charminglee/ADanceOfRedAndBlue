use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use serde::Deserialize;
use serde_json::{Value, json};

use crate::builder::model::supports_terminal_event;

#[derive(Clone, Debug)]
pub struct TileSnapshot {
    pub angle: f64,
    pub actions: Vec<Value>,
}

#[derive(Deserialize)]
pub struct Step {
    pub center: [f32; 2],
    pub direction: f64,
    pub heading: f64,
    pub midspin: bool,
    pub time: f64,
    pub end: f64,
    pub kind: String,
    pub count_in_length: f64,
    pub opening_origin: Option<f64>,
}

#[derive(Deserialize)]
pub struct ChartGeometry {
    pub steps: Vec<Step>,
    pub end_center: [f32; 2],
}

pub struct Chart {
    pub source: Value,
    pub path: Option<PathBuf>,
    pub title: String,
    pub steps: Arc<[Step]>,
    pub sections: Vec<(usize, String)>,
    pub duration: f64,
    end_center: [f32; 2],
    details: BTreeMap<usize, (String, String)>,
}

impl Chart {
    pub fn from_source(source: Value, path: Option<PathBuf>, geometry: ChartGeometry) -> Self {
        let ChartGeometry { steps, end_center } = geometry;
        let duration = (steps.last().unwrap().end + 0.8).max(0.8);
        let title = source["settings"]["song"]
            .as_str()
            .filter(|name| !name.trim().is_empty())
            .or_else(|| path.as_deref()?.file_stem()?.to_str())
            .unwrap_or("未命名谱面")
            .to_owned();

        let mut sections = BTreeMap::from([(0, "起点".to_owned())]);
        let mut details = BTreeMap::new();
        if let Some(actions) = source["actions"].as_array() {
            for action in actions.iter().filter(|action| action["active"] != false) {
                let Some(floor) = action["floor"]
                    .as_u64()
                    .and_then(|floor| usize::try_from(floor).ok())
                    .filter(|&floor| floor < steps.len())
                else {
                    continue;
                };
                let event_type = action["eventType"]
                    .as_str()
                    .or_else(|| action["event_type"].as_str());
                match event_type {
                    Some("Checkpoint") => {
                        let offset = action["tileOffset"]
                            .as_i64()
                            .or_else(|| action["tile_offset"].as_i64())
                            .unwrap_or(0);
                        let target = floor.saturating_add_signed(offset as isize);
                        if target < steps.len() {
                            sections.insert(target, format!("检查点 · 第 {target} 砖"));
                        }
                    }
                    Some("EditorComment") => {
                        if let Some(note) =
                            action["comment"].as_str().filter(|note| !note.is_empty())
                        {
                            details
                                .entry(floor)
                                .or_insert_with(|| (note.to_owned(), String::new()));
                        }
                    }
                    _ => (),
                }
            }
        }
        if let Some(markers) = source["sections"].as_array() {
            for marker in markers {
                if let (Some(floor), Some(name)) =
                    (marker["floor"].as_u64(), marker["name"].as_str())
                    && floor <= steps.len() as u64
                    && !name.trim().is_empty()
                {
                    let name = if floor as usize + 1 == steps.len() && name == "终点" {
                        "终点前"
                    } else {
                        name
                    };
                    sections.insert(floor as usize, name.to_owned());
                }
            }
        }
        sections
            .entry(steps.len())
            .or_insert_with(|| "终点".to_owned());
        if let Some(tiles) = source["tiles"].as_array() {
            for (index, tile) in tiles.iter().enumerate() {
                let floor = tile["floor"].as_u64().unwrap_or(index as u64);
                let note = tile["note"].as_str().unwrap_or_default();
                let instrument = tile["instrument"].as_str().unwrap_or_default();
                if floor <= steps.len() as u64 && !(note.is_empty() && instrument.is_empty()) {
                    details.insert(floor as usize, (note.to_owned(), instrument.to_owned()));
                }
            }
        }

        Self {
            source,
            path,
            title,
            steps: steps.into(),
            sections: sections.into_iter().collect(),
            duration,
            end_center,
            details,
        }
    }

    pub fn details(&self, floor: usize) -> (&str, &str) {
        self.details
            .get(&floor)
            .map_or(("—", "—"), |(note, instrument)| {
                (
                    if note.is_empty() {
                        "—"
                    } else {
                        note.as_str()
                    },
                    if instrument.is_empty() {
                        "—"
                    } else {
                        instrument.as_str()
                    },
                )
            })
    }

    pub fn floor_at(&self, time: f64) -> usize {
        self.steps.partition_point(|step| step.end <= time)
    }

    pub fn tile_location(&self, floor: usize) -> ([f32; 2], f64) {
        self.steps.get(floor).map_or_else(
            || (self.end_center, self.steps.last().unwrap().end),
            |step| (step.center, step.time),
        )
    }

    pub fn angle_at(&self, floor: usize) -> Option<f64> {
        let key = angle_key(&self.source);
        self.source.get(key)?.get(floor)?.as_f64()
    }

    pub fn redirected(&self, floor: usize, angle: u16) -> Option<Value> {
        self.set_angle(floor, f64::from(angle))
    }

    pub fn set_angle(&self, floor: usize, angle: f64) -> Option<Value> {
        if !angle.is_finite() {
            return None;
        }
        let key = angle_key(&self.source);
        let current = self.source.get(key)?.get(floor)?.as_f64()?;
        if (current - angle).abs() < 1e-9 {
            return None;
        }
        let mut source = self.source.clone();
        write_angle(&mut source, floor, angle);
        source.as_object_mut().unwrap().remove("pathData");
        Some(source)
    }

    pub fn insert_tile_in_direction(&self, floor: usize, angle: u16) -> Option<Value> {
        // 方向数组记录出段。新砖接续原出段，原砖保留自己的事件。
        let outgoing = self.angle_at(floor)?;
        let mut source = self.insert_tiles_at(
            floor + 1,
            &[TileSnapshot {
                angle: outgoing,
                actions: Vec::new(),
            }],
        )?;
        write_angle(&mut source, floor, f64::from(angle));
        if source["settings"].get("note_count").is_some() {
            let note_count = source[angle_key(&source)]
                .as_array()?
                .iter()
                .filter(|angle| angle.as_f64() != Some(999.0))
                .count();
            source["settings"]["note_count"] = json!(note_count);
        }
        Some(source)
    }

    pub fn extended(&self) -> Value {
        let key = angle_key(&self.source);
        let mut source = self.source.clone();
        let direction = self.steps.last().unwrap().direction;
        source[key]
            .as_array_mut()
            .unwrap()
            .push(json!(direction));
        shift_references_for_insert(&mut source, self.steps.len(), 1);
        source.as_object_mut().unwrap().remove("pathData");
        source
    }

    pub fn snapshot_tile(&self, floor: usize) -> Option<TileSnapshot> {
        let angle = self.angle_at(floor)?;
        Some(TileSnapshot {
            angle,
            actions: self.tile_events(floor),
        })
    }

    pub fn tile_events(&self, floor: usize) -> Vec<Value> {
        self.source
            .get("actions")
            .and_then(Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter(|action| {
                        action
                            .get("floor")
                            .and_then(Value::as_u64)
                            .is_some_and(|f| f as usize == floor)
                    })
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn insert_tiles_at(&self, insert_at: usize, tiles: &[TileSnapshot]) -> Option<Value> {
        if tiles.is_empty() {
            return None;
        }
        let key = angle_key(&self.source);
        let mut source = self.source.clone();
        let angles = source.get_mut(key)?.as_array_mut()?;
        let old_len = angles.len();
        let insert_at = insert_at.min(old_len);
        let delta = tiles.len();
        let inserted: Vec<Value> = tiles.iter().map(|t| format_angle_json(t.angle)).collect();
        angles.splice(insert_at..insert_at, inserted);

        shift_references_for_insert(&mut source, insert_at, delta);

        let has_actions = tiles.iter().any(|t| !t.actions.is_empty());
        if has_actions {
            let root = source.as_object_mut()?;
            let actions = root
                .entry("actions".to_owned())
                .or_insert_with(|| Value::Array(Vec::new()))
                .as_array_mut()?;
            for (offset, tile) in tiles.iter().enumerate() {
                let target_floor = insert_at + offset;
                for action in &tile.actions {
                    let mut cloned = action.clone();
                    if let Some(map) = cloned.as_object_mut() {
                        map.insert("floor".into(), json!(target_floor));
                    }
                    actions.push(cloned);
                }
            }
        }
        if let Some(root) = source.as_object_mut() {
            root.remove("pathData");
        }
        Some(source)
    }

    pub fn apply_tile_events(&self, floors: &[usize], copied_actions: &[Value]) -> Option<Value> {
        let end = self.steps.len();
        let terminal_actions: Vec<_> = copied_actions
            .iter()
            .filter(|action| {
                action["event_type"]
                    .as_str()
                    .or_else(|| action["eventType"].as_str())
                    .is_some_and(supports_terminal_event)
            })
            .cloned()
            .collect();
        let mut targets: Vec<usize> = floors
            .iter()
            .copied()
            .filter(|&floor| {
                floor < end
                    || (floor == end && (copied_actions.is_empty() || !terminal_actions.is_empty()))
            })
            .collect();
        targets.sort_unstable();
        targets.dedup();
        if targets.is_empty() {
            return None;
        }
        let target_set: HashSet<usize> = targets.iter().copied().collect();

        let mut source = self.source.clone();
        {
            let root = source.as_object_mut()?;
            let actions = root
                .entry("actions".to_owned())
                .or_insert_with(|| Value::Array(Vec::new()))
                .as_array_mut()?;
            actions.retain(|action| {
                action
                    .get("floor")
                    .and_then(Value::as_u64)
                    .is_none_or(|f| !target_set.contains(&(f as usize)))
            });
            for &floor in &targets {
                let copied = if floor == end {
                    &terminal_actions
                } else {
                    copied_actions
                };
                for action in copied {
                    let mut cloned = action.clone();
                    if let Some(map) = cloned.as_object_mut() {
                        map.insert("floor".into(), json!(floor));
                    }
                    actions.push(cloned);
                }
            }
            root.remove("pathData");
        }
        Some(source)
    }

    pub fn delete_tiles_set(&self, floors: &[usize]) -> Option<Value> {
        let key = angle_key(&self.source);
        let old_len = self.source.get(key)?.as_array()?.len();
        let remove_set: HashSet<usize> = floors.iter().copied().filter(|&f| f < old_len).collect();
        if remove_set.is_empty() || remove_set.len() >= old_len {
            return None;
        }
        let mut source = self.source.clone();
        {
            let angles = source.get_mut(key)?.as_array_mut()?;
            let mut idx = 0usize;
            angles.retain(|_| {
                let keep = !remove_set.contains(&idx);
                idx += 1;
                keep
            });
        }
        let mut removed_before = Vec::with_capacity(old_len + 1);
        let mut count = 0usize;
        for f in 0..old_len {
            removed_before.push(count);
            if remove_set.contains(&f) {
                count += 1;
            }
        }
        removed_before.push(count);
        let remap_floor = |floor: usize| -> Option<usize> {
            if remove_set.contains(&floor) {
                None
            } else {
                let shifted = removed_before
                    .get(floor)
                    .copied()
                    .unwrap_or(count);
                Some(floor.saturating_sub(shifted))
            }
        };
        let remap_start_ref = |offset: i64| -> i64 {
            if offset < 0 {
                return offset;
            }
            let idx = (offset as usize).min(old_len);
            (offset - removed_before[idx] as i64).max(0)
        };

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
                let Some(new_floor) = remap_floor(floor) else {
                    continue;
                };
                map.insert("floor".into(), json!(new_floor));
                for ref_key in ["start_tile", "end_tile", "relative_to", "target_tile"] {
                    if let Some(arr) = map.get_mut(ref_key).and_then(Value::as_array_mut)
                        && arr.len() == 2
                        && arr[1].as_str() == Some("Start")
                        && let Some(offset) = arr[0].as_i64()
                    {
                        arr[0] = json!(remap_start_ref(offset));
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
                let Some(new_floor) = remap_floor(floor) else {
                    continue;
                };
                if let Some(obj) = marker.as_object_mut() {
                    obj.insert("floor".into(), json!(new_floor));
                }
                kept.push(marker);
            }
            *sections = kept;
        }
        if let Some(tiles) = source.get_mut("tiles").and_then(Value::as_array_mut) {
            let mut kept = Vec::with_capacity(tiles.len());
            for (index, mut tile) in tiles.drain(..).enumerate() {
                let floor = tile["floor"].as_u64().unwrap_or(index as u64) as usize;
                let Some(new_floor) = remap_floor(floor) else {
                    continue;
                };
                if let Some(obj) = tile.as_object_mut() {
                    obj.insert("floor".into(), json!(new_floor));
                }
                kept.push(tile);
            }
            *tiles = kept;
        }
        if let Some(root) = source.as_object_mut() {
            root.remove("pathData");
        }
        Some(source)
    }
}

fn write_angle(source: &mut Value, floor: usize, angle: f64) {
    let key = angle_key(source);
    let angle = format_angle_json(angle);
    source[key][floor] = angle.clone();
    if let Some(tiles) = source.get_mut("tiles").and_then(Value::as_array_mut) {
        for (index, tile) in tiles.iter_mut().enumerate() {
            if tile["floor"].as_u64().unwrap_or(index as u64) == floor as u64
                && let Some(tile) = tile.as_object_mut()
                && tile.contains_key("angle")
            {
                tile.insert("angle".into(), angle.clone());
            }
        }
    }
}

fn format_angle_json(angle: f64) -> Value {
    if (angle - angle.round()).abs() < 1e-9 && angle.abs() < 1e12 {
        json!(angle.round() as i64)
    } else {
        json!(angle)
    }
}

fn shift_references_for_insert(source: &mut Value, insert_at: usize, delta: usize) {
    if let Some(actions) = source.get_mut("actions").and_then(Value::as_array_mut) {
        for action in actions.iter_mut() {
            let Some(map) = action.as_object_mut() else {
                continue;
            };
            if let Some(floor) = map.get("floor").and_then(Value::as_u64).map(|f| f as usize)
                && floor >= insert_at
            {
                map.insert("floor".into(), json!(floor + delta));
            }
            for ref_key in ["start_tile", "end_tile", "relative_to", "target_tile"] {
                if let Some(arr) = map.get_mut(ref_key).and_then(Value::as_array_mut)
                    && arr.len() == 2
                    && arr[1].as_str() == Some("Start")
                    && let Some(offset) = arr[0].as_i64()
                    && offset >= insert_at as i64
                {
                    arr[0] = json!(offset + delta as i64);
                }
            }
        }
    }
    if let Some(sections) = source.get_mut("sections").and_then(Value::as_array_mut) {
        for marker in sections.iter_mut() {
            if let Some(floor) = marker.get("floor").and_then(Value::as_u64).map(|f| f as usize)
                && floor >= insert_at
                && let Some(obj) = marker.as_object_mut()
            {
                obj.insert("floor".into(), json!(floor + delta));
            }
        }
    }
    if let Some(tiles) = source.get_mut("tiles").and_then(Value::as_array_mut) {
        for (index, tile) in tiles.iter_mut().enumerate() {
            let floor = tile["floor"].as_u64().unwrap_or(index as u64) as usize;
            if floor >= insert_at
                && let Some(obj) = tile.as_object_mut()
            {
                obj.insert("floor".into(), json!(floor + delta));
            }
        }
    }
}

fn angle_key(source: &Value) -> &'static str {
    if source.get("angle_data").is_some() {
        "angle_data"
    } else {
        "angleData"
    }
}

fn find_song_in_dirs(directory: &Path, filename: &Path) -> Option<PathBuf> {
    let in_chart_folder = directory.join(filename);
    if in_chart_folder.is_file() {
        return Some(in_chart_folder);
    }
    if let Some(parent) = directory.parent() {
        let in_songs = parent.join("songs").join(filename);
        if in_songs.is_file() {
            return Some(in_songs);
        }
    }
    for ancestor in directory.ancestors() {
        let in_assets = ancestor.join("assets").join("songs").join(filename);
        if in_assets.is_file() {
            return Some(in_assets);
        }
    }
    None
}

pub fn song_file_from_source(source: &Value, chart_path: &Path) -> Option<PathBuf> {
    let directory = chart_path.parent()?;
    if let Some(filename) = source["settings"]["songFilename"]
        .as_str()
        .or_else(|| source["settings"]["song_filename"].as_str())
        .filter(|name| !name.is_empty())
    {
        let filename = Path::new(filename);
        if filename.file_name() == Some(filename.as_os_str())
            && let Some(found) = find_song_in_dirs(directory, filename)
        {
            return Some(found);
        }
    }
    let stem = chart_path.file_stem()?.to_str()?;
    for ext in ["ogg", "wav", "mp3", "flac"] {
        let candidate = PathBuf::from(format!("{stem}.{ext}"));
        if let Some(found) = find_song_in_dirs(directory, &candidate) {
            return Some(found);
        }
    }
    None
}

pub fn blank_source() -> Value {
    json!({
        "angle_data": [0.0],
        "settings": { "bpm": 120.0, "song_filename": "", "tile_shape": "Long" },
        "actions": [],
    })
}

pub fn format_chart_json(source: &Value) -> String {
    let mut out = String::new();
    write_pretty_json(&mut out, source, 0, None);
    out.push('\n');
    out
}

fn write_pretty_json(out: &mut String, value: &Value, depth: usize, parent_key: Option<&str>) {
    match value {
        Value::Object(map) => {
            if map.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push_str("{\n");
            let next = depth + 1;
            for (index, (key, val)) in map.iter().enumerate() {
                push_indent(out, next);
                out.push_str(&serde_json::to_string(key).unwrap());
                out.push_str(": ");
                write_pretty_json(out, val, next, Some(key.as_str()));
                if index + 1 < map.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            push_indent(out, depth);
            out.push('}');
        }
        Value::Array(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            let all_scalars = items
                .iter()
                .all(|item| !matches!(item, Value::Object(_) | Value::Array(_)));
            let is_angle_array = matches!(parent_key, Some("angle_data" | "angleData"));
            if all_scalars && !is_angle_array && items.len() <= 6 {
                out.push('[');
                for (index, item) in items.iter().enumerate() {
                    if index > 0 {
                        out.push_str(", ");
                    }
                    out.push_str(&serde_json::to_string(item).unwrap());
                }
                out.push(']');
                return;
            }
            if all_scalars && is_angle_array {
                if items.len() <= 16 {
                    out.push('[');
                    for (index, item) in items.iter().enumerate() {
                        if index > 0 {
                            out.push_str(", ");
                        }
                        out.push_str(&serde_json::to_string(item).unwrap());
                    }
                    out.push(']');
                    return;
                }
                out.push_str("[\n");
                let next = depth + 1;
                for (row_idx, chunk) in items.chunks(16).enumerate() {
                    push_indent(out, next);
                    for (col_idx, item) in chunk.iter().enumerate() {
                        if col_idx > 0 {
                            out.push_str(", ");
                        }
                        out.push_str(&serde_json::to_string(item).unwrap());
                    }
                    if (row_idx + 1) * 16 < items.len() {
                        out.push(',');
                    }
                    out.push('\n');
                }
                push_indent(out, depth);
                out.push(']');
                return;
            }
            out.push_str("[\n");
            let next = depth + 1;
            for (index, item) in items.iter().enumerate() {
                push_indent(out, next);
                write_pretty_json(out, item, next, None);
                if index + 1 < items.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            push_indent(out, depth);
            out.push(']');
        }
        _ => out.push_str(&serde_json::to_string(value).unwrap()),
    }
}

fn push_indent(out: &mut String, depth: usize) {
    for _ in 0..depth {
        out.push_str("  ");
    }
}

pub fn read_document(path: &Path) -> Result<Value, String> {
    let bytes = fs::read(path).map_err(|error| error.to_string())?;
    serde_json::from_slice(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes))
        .map_err(|error| format!("JSON 解析失败（{error}）"))
}

pub fn is_adrb_project(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("adrb"))
}

pub fn is_py_chart(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("py"))
}

pub fn is_audio_file(path: &Path) -> bool {
    path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| {
        ext.eq_ignore_ascii_case("ogg")
            || ext.eq_ignore_ascii_case("wav")
            || ext.eq_ignore_ascii_case("mp3")
            || ext.eq_ignore_ascii_case("flac")
    })
}

pub fn is_cover_file(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
}

pub fn accepts_drop(path: &Path) -> bool {
    is_adrb_project(path)
        || is_audio_file(path)
        || is_cover_file(path)
        || path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| {
            ext.eq_ignore_ascii_case("adofai")
                || ext.eq_ignore_ascii_case("json")
                || ext.eq_ignore_ascii_case("txt")
                || ext.eq_ignore_ascii_case("py")
        })
}

pub fn timecode(seconds: f64) -> String {
    let milliseconds = (seconds.max(0.0) * 1000.0).round() as u64;
    format!(
        "{:02}:{:02}.{:03}",
        milliseconds / 60_000,
        milliseconds / 1000 % 60,
        milliseconds % 1000
    )
}

#[cfg(test)]
mod tests {
    use std::fs;

    use serde_json::json;
    use tempfile::tempdir;

    use super::{Chart, ChartGeometry, Step, accepts_drop, is_py_chart};

    fn sample_steps() -> ChartGeometry {
        let steps = vec![
            Step {
                center: [0.0, 0.0],
                direction: 0.0,
                heading: 180.0,
                midspin: false,
                time: 0.0,
                end: 0.5,
                kind: "普通砖".into(),
                count_in_length: 0.0,
                opening_origin: None,
            },
            Step {
                center: [1.0, 0.0],
                direction: 90.0,
                heading: 180.0,
                midspin: false,
                time: 0.5,
                end: 1.0,
                kind: "Checkpoint".into(),
                count_in_length: 0.0,
                opening_origin: None,
            },
        ];
        ChartGeometry {
            steps,
            end_center: [1.0, -1.0],
        }
    }

    #[test]
    fn inserts_a_tile_along_the_chosen_outgoing_angle() {
        let chart = Chart::from_source(
            json!({
                "angle_data": [0, 90],
                "settings": { "note_count": 2 },
                "actions": [
                    { "floor": 0, "event_type": "Twirl" },
                    { "floor": 1, "event_type": "Checkpoint" }
                ],
                "tiles": [
                    { "angle": 0, "note": "起点" },
                    { "angle": 90, "note": "检查点" }
                ]
            }),
            None,
            sample_steps(),
        );

        let inserted = chart.insert_tile_in_direction(0, 45).unwrap();
        assert_eq!(inserted["angle_data"], json!([45, 0, 90]));
        assert_eq!(inserted["settings"]["note_count"], json!(3));
        assert_eq!(inserted["actions"][0], chart.source["actions"][0]);
        assert_eq!(inserted["actions"][1]["floor"], json!(2));
        assert_eq!(inserted["tiles"][0], json!({ "angle": 45, "note": "起点" }));
        assert_eq!(inserted["tiles"][1]["floor"], json!(2));

        let appended = chart.insert_tile_in_direction(1, 270).unwrap();
        assert_eq!(appended["angle_data"], json!([0, 270, 90]));
        assert_eq!(appended["actions"], chart.source["actions"]);
    }

    #[test]
    fn terminal_events_follow_the_end_and_reject_rhythm_events_on_paste() {
        let chart = Chart::from_source(
            json!({
                "angle_data": [0, 90],
                "sections": [{"floor": 1, "name": "终点"}],
                "actions": [{"floor": 2, "event_type": "Bloom"}]
            }),
            None,
            sample_steps(),
        );
        assert_eq!(chart.sections.last().unwrap(), &(2, "终点".to_owned()));
        assert_eq!(chart.sections[1], (1, "终点前".to_owned()));
        assert_eq!(chart.tile_location(2), ([1.0, -1.0], 1.0));
        assert_eq!(chart.floor_at(1.0), 2);
        assert!(chart.snapshot_tile(2).is_none());
        assert_eq!(
            chart.tile_events(2),
            vec![json!({"floor": 2, "event_type": "Bloom"})]
        );
        assert_eq!(chart.extended()["actions"][0]["floor"], json!(3));
        assert_eq!(
            chart.delete_tiles_set(&[0, 2]).unwrap()["actions"][0]["floor"],
            json!(1)
        );
        let twirl = json!({"floor": 0, "event_type": "Twirl"});
        let flash = json!({"floor": 0, "event_type": "Flash"});
        assert!(
            chart
                .apply_tile_events(&[2], std::slice::from_ref(&twirl))
                .is_none()
        );
        let pasted = chart.apply_tile_events(&[1, 2], &[twirl, flash]).unwrap();
        assert_eq!(
            pasted["actions"],
            json!([
                {"floor": 1, "event_type": "Twirl"},
                {"floor": 1, "event_type": "Flash"},
                {"floor": 2, "event_type": "Flash"}
            ])
        );
    }

    #[test]
    fn recognizes_py_chart_extensions_and_edits() {
        assert!(is_py_chart(std::path::Path::new("get_after_it.py")));
        assert!(accepts_drop(std::path::Path::new("get_after_it.py")));
        assert!(accepts_drop(std::path::Path::new("chart.json")));

        let source = json!({
            "angle_data": [0.0, 90.0],
            "settings": { "bpm": 120.0, "audio_segments": [[0, "adrb.chart.demo.0"]] },
            "actions": [
                { "floor": 1, "event_type": "Checkpoint", "tile_offset": 0 }
            ]
        });
        let dir = tempdir().unwrap();
        let chart_path = dir.path().join("src/bp/adrb_scripts/lib/charts/demo.py");
        let song_path = dir.path().join("assets/songs/demo.ogg");
        fs::create_dir_all(chart_path.parent().unwrap()).unwrap();
        fs::create_dir_all(song_path.parent().unwrap()).unwrap();
        fs::write(&chart_path, b"CHART = {}").unwrap();
        fs::write(&song_path, b"ogg").unwrap();

        let chart = Chart::from_source(source.clone(), Some(chart_path.clone()), sample_steps());
        assert_eq!(chart.title, "demo");
        assert_eq!(super::song_file_from_source(&source, &chart_path), Some(song_path));
        assert!(
            chart
                .sections
                .iter()
                .any(|(floor, label)| *floor == 1 && label == "检查点 · 第 1 砖")
        );

        let redirected = chart.redirected(0, 45).unwrap();
        assert_eq!(redirected["angle_data"][0], json!(45));
        let extended = chart.extended();
        assert_eq!(extended["angle_data"].as_array().unwrap().len(), 3);

        let formatted = super::format_chart_json(&extended);
        let reparsed: serde_json::Value = serde_json::from_str(&formatted).unwrap();
        assert_eq!(reparsed, extended);
    }
}
