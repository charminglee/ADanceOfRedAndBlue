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
                match action["eventType"].as_str() {
                    Some("Checkpoint") => {
                        let target = floor.saturating_add_signed(
                            action["tileOffset"].as_i64().unwrap_or(0) as isize,
                        );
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

    pub fn song_file(&self) -> Option<PathBuf> {
        let filename = self.source["settings"]["songFilename"].as_str()?;
        let filename = Path::new(filename);
        if filename.file_name()? != filename.as_os_str() {
            return None;
        }
        let directory = self.path.as_deref()?.parent()?;
        let in_chart_folder = directory.join(filename);
        if in_chart_folder.is_file() {
            return Some(in_chart_folder);
        }
        let in_songs = directory.parent()?.join("songs").join(filename);
        in_songs.is_file().then_some(in_songs)
    }

    pub fn floor_at(&self, time: f64) -> usize {
        self.steps
            .partition_point(|step| step.end <= time)
            .min(self.steps.len() - 1)
    }

    pub fn redirected(&self, floor: usize, angle: u16) -> Option<Value> {
        if self.source["angleData"][floor].as_f64() == Some(f64::from(angle)) {
            return None;
        }
        let mut source = self.source.clone();
        let next = json!(angle);
        source["angleData"][floor] = next.clone();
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
        let mut source = self.source.clone();
        let direction = self.steps.last().unwrap().direction;
        source["angleData"]
            .as_array_mut()
            .unwrap()
            .push(json!(direction));
        source.as_object_mut().unwrap().remove("pathData");
        source
    }
}

pub fn blank_source() -> Value {
    json!({
        "angleData": [0.0],
        "settings": { "version": 14, "song": "", "songFilename": "", "bpm": 120.0, "pitch": 100, "offset": 0 },
        "actions": [],
        "decorations": [],
    })
}

pub fn read_document(path: &Path) -> Result<Value, String> {
    let bytes = fs::read(path).map_err(|error| error.to_string())?;
    serde_json::from_slice(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes))
        .map_err(|error| format!("JSON 解析失败（{error}）"))
}

pub fn accepts_drop(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("adofai") || ext.eq_ignore_ascii_case("txt"))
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
