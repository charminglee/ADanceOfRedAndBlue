use std::{
    collections::BTreeMap,
    fs,
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
pub struct Step {
    pub center: [f32; 2],
    pub direction: f64,
    pub heading: f64,
    pub midspin: bool,
    pub time: f64,
    pub end: f64,
    pub kind: String,
}

pub struct Chart {
    pub source: Value,
    pub path: Option<PathBuf>,
    pub title: String,
    pub steps: Arc<[Step]>,
    pub sections: Vec<(usize, String)>,
    pub duration: f64,
    details: BTreeMap<usize, (String, String)>,
}

impl Chart {
    pub fn from_source(source: Value, path: Option<PathBuf>, steps: Vec<Step>) -> Self {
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
                    && floor < steps.len() as u64
                    && !name.trim().is_empty()
                {
                    sections.insert(floor as usize, name.to_owned());
                }
            }
        }
        if let Some(last) = steps.len().checked_sub(1)
            && last > 0
        {
            sections.entry(last).or_insert_with(|| "终点".to_owned());
        }
        if let Some(tiles) = source["tiles"].as_array() {
            for (index, tile) in tiles.iter().enumerate() {
                let floor = tile["floor"].as_u64().unwrap_or(index as u64);
                let note = tile["note"].as_str().unwrap_or_default();
                let instrument = tile["instrument"].as_str().unwrap_or_default();
                if floor < steps.len() as u64 && !(note.is_empty() && instrument.is_empty()) {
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
        self.steps
            .partition_point(|step| step.end <= time)
            .min(self.steps.len() - 1)
    }

    pub fn redirected(&self, floor: usize, angle: u16) -> Option<Value> {
        let key = angle_key(&self.source);
        if self.source[key][floor].as_f64() == Some(f64::from(angle)) {
            return None;
        }
        let mut source = self.source.clone();
        let next = json!(angle);
        source[key][floor] = next.clone();
        if let Some(tiles) = source.get_mut("tiles").and_then(Value::as_array_mut) {
            for (index, tile) in tiles.iter_mut().enumerate() {
                if tile["floor"].as_u64().unwrap_or(index as u64) == floor as u64
                    && let Some(tile) = tile.as_object_mut()
                    && tile.contains_key("angle")
                {
                    tile.insert("angle".into(), next.clone());
                }
            }
        }
        source.as_object_mut().unwrap().remove("pathData");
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
        source.as_object_mut().unwrap().remove("pathData");
        source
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

pub fn accepts_drop(path: &Path) -> bool {
    is_adrb_project(path)
        || is_audio_file(path)
        || path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| {
            ext.eq_ignore_ascii_case("adofai")
                || ext.eq_ignore_ascii_case("json")
                || ext.eq_ignore_ascii_case("txt")
                || ext.eq_ignore_ascii_case("py")
        })
}

pub fn write_text(path: &Path, content: &str) -> Result<(), String> {
    let directory = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    (|| -> gpui::Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(directory)?;
        file.as_file_mut().write_all(content.as_bytes())?;
        file.as_file().sync_all()?;
        file.persist(path)?;
        Ok(())
    })()
    .map_err(|error| error.to_string())
}

pub fn write_document(path: &Path, source: &Value) -> Result<(), String> {
    let directory = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    (|| -> gpui::Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(directory)?;
        {
            let mut output = BufWriter::new(file.as_file_mut());
            serde_json::to_writer_pretty(&mut output, source)?;
            output.write_all(b"\n")?;
            output.flush()?;
        }
        file.as_file().sync_all()?;
        file.persist(path)?;
        Ok(())
    })()
    .map_err(|error| error.to_string())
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

    use super::{Chart, Step, accepts_drop, is_py_chart};

    fn sample_steps() -> Vec<Step> {
        vec![
            Step {
                center: [0.0, 0.0],
                direction: 0.0,
                heading: 180.0,
                midspin: false,
                time: 0.0,
                end: 0.5,
                kind: "普通砖".into(),
            },
            Step {
                center: [1.0, 0.0],
                direction: 90.0,
                heading: 180.0,
                midspin: false,
                time: 0.5,
                end: 1.0,
                kind: "Checkpoint".into(),
            },
        ]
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
