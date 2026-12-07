use std::{
    collections::BTreeMap,
    fs,
    io::{BufWriter, Write},
    path::{Path, PathBuf},
    sync::Arc,
};

use serde_json::{Value, json};

const MIDSPIN: f64 = 999.0;
const DEFAULT_BPM: f64 = 120.0;

#[derive(Clone, Copy)]
pub enum Badge {
    Checkpoint,
    Speed(bool),
    Twirl,
    Pause,
}

#[derive(Clone, Copy)]
struct Motion {
    time: f64,
    angle: f64,
    bpm: f64,
}

pub struct Step {
    pub center: [f32; 2],
    pub direction: f64,
    pub incoming: f64,
    pub heading: f64,
    pub midspin: bool,
    pub clockwise: f64,
    pub turn: f64,
    pub time: f64,
    pub end: f64,
    pub bpm: f64,
    pub icon: Option<Badge>,
    pub kind: String,
    motion: Vec<Motion>,
}

impl Step {
    pub fn swept_angle(&self, time: f64) -> f64 {
        let piece = self
            .motion
            .iter()
            .rev()
            .find(|piece| piece.time <= time)
            .unwrap_or(&self.motion[0]);
        (piece.angle + (time - piece.time) * piece.bpm * 3.0).clamp(0.0, self.turn)
    }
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
    pub fn new() -> Self {
        let source = json!({
            "angleData": [0.0],
            "settings": { "version": 14, "song": "", "songFilename": "", "bpm": DEFAULT_BPM, "pitch": 100, "offset": 0 },
            "actions": [],
            "decorations": [],
        });
        Self::from_source(source, None).expect("新建谱面使用固定的有效设置")
    }

    pub fn open(path: PathBuf) -> Result<Self, String> {
        let bytes = fs::read(&path).map_err(|error| error.to_string())?;
        let source = serde_json::from_slice(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes))
            .map_err(|error| format!("JSON 解析失败（{error}）"))?;
        Self::from_source(source, Some(path))
    }

    fn from_source(source: Value, path: Option<PathBuf>) -> Result<Self, String> {
        let steps = compile(&source)?;
        let duration = duration(&steps);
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

        Ok(Self {
            source,
            path,
            title,
            steps,
            sections: sections.into_iter().collect(),
            duration,
            details,
        })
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

    pub fn set_direction(&mut self, floor: usize, angle: u16) -> Result<bool, String> {
        let next = json!(angle);
        if self.source["angleData"][floor].as_f64() == Some(f64::from(angle)) {
            return Ok(false);
        }
        let previous = std::mem::replace(&mut self.source["angleData"][floor], next.clone());
        if let Err(error) = self.recompute() {
            self.source["angleData"][floor] = previous;
            return Err(error);
        }
        if let Some(tiles) = self.source.get_mut("tiles").and_then(Value::as_array_mut) {
            for (index, tile) in tiles.iter_mut().enumerate() {
                if tile["floor"].as_u64().unwrap_or(index as u64) == floor as u64
                    && let Some(tile) = tile.as_object_mut()
                    && tile.contains_key("angle")
                {
                    tile.insert("angle".into(), next.clone());
                }
            }
        }
        self.source.as_object_mut().unwrap().remove("pathData");
        Ok(true)
    }

    pub fn append(&mut self) -> Result<usize, String> {
        let direction = self.steps.last().unwrap().direction;
        let angles = self.source["angleData"].as_array_mut().unwrap();
        let index = angles.len();
        angles.push(json!(direction));
        if let Err(error) = self.recompute() {
            self.source["angleData"].as_array_mut().unwrap().pop();
            return Err(error);
        }
        self.source.as_object_mut().unwrap().remove("pathData");
        Ok(index)
    }

    fn recompute(&mut self) -> Result<(), String> {
        self.steps = compile(&self.source)?;
        self.duration = duration(&self.steps);
        Ok(())
    }
}

fn duration(steps: &[Step]) -> f64 {
    (steps.last().unwrap().end + 0.8).max(0.8)
}

fn compile(source: &Value) -> Result<Arc<[Step]>, String> {
    let angles = source["angleData"]
        .as_array()
        .filter(|angles| !angles.is_empty())
        .ok_or("谱面需要非空的 angleData 数组")?;
    let mut bpm = source["settings"]["bpm"].as_f64().unwrap_or(DEFAULT_BPM);
    if !(bpm > 0.0 && (bpm * 3.0).is_finite() && (60.0 / bpm).is_finite()) {
        return Err("BPM 必须是有效的正数".into());
    }
    let mut actions = vec![Vec::new(); angles.len()];
    if let Some(events) = source["actions"].as_array() {
        for event in events.iter().filter(|action| action["active"] != false) {
            if let Some(floor) = event["floor"]
                .as_u64()
                .filter(|&floor| floor < angles.len() as u64)
            {
                actions[floor as usize].push(event);
            }
        }
    }
    let mut incoming = angles
        .iter()
        .filter_map(Value::as_f64)
        .find(|&angle| angle != MIDSPIN)
        .ok_or("谱面需要至少一块可击打地砖")?
        .rem_euclid(360.0);
    let mut time = source["settings"]["offset"].as_f64().unwrap_or_default() / 1000.0 - 60.0 / bpm;
    if source["settings"]["separateCountdownTime"] == false {
        time += source["settings"]["countdownTicks"].as_f64().unwrap_or(4.0) * 60.0 / bpm;
    }
    let (mut x, mut y, mut clockwise) = (0.0_f64, 0.0_f64, 1.0_f64);
    let mut steps = Vec::with_capacity(angles.len());
    for (floor, (angle, actions)) in angles.iter().zip(actions).enumerate() {
        let angle = angle
            .as_f64()
            .ok_or_else(|| format!("第 {floor} 砖的角度必须是数值"))?;
        let heading = (incoming + 180.0).rem_euclid(360.0);
        let midspin = angle == MIDSPIN;
        let direction = if midspin {
            heading
        } else {
            angle.rem_euclid(360.0)
        };
        let mut kinds = Vec::new();
        let mut pause = 0.0;
        let mut twirl = false;
        let mut checkpoint = false;
        let mut speeds = Vec::new();
        for action in actions {
            match action["eventType"].as_str() {
                Some("Twirl") => twirl = !twirl,
                Some("Checkpoint") => checkpoint = true,
                Some("Pause") => pause += action["duration"].as_f64().unwrap_or_default().max(0.0),
                Some("SetSpeed") => {
                    speeds.push((action["angleOffset"].as_f64().unwrap_or_default(), action))
                }
                _ => (),
            }
        }
        if twirl {
            clockwise = -clockwise;
        }
        let sweep = (clockwise * (heading - direction)).rem_euclid(360.0);
        let turn = if midspin {
            0.0
        } else if sweep == 0.0 {
            360.0
        } else {
            sweep
        };
        let initial_bpm = bpm;
        let mut changes = vec![(0.0, bpm)];
        speeds.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (angle, action) in &speeds {
            if *angle < 0.0 || *angle > turn {
                return Err(format!("第 {floor} 砖的变速角偏移超出出段转角"));
            }
            bpm = if action["speedType"]
                .as_str()
                .is_some_and(|kind| kind.eq_ignore_ascii_case("multiplier"))
            {
                bpm * action["bpmMultiplier"].as_f64().unwrap_or_default()
            } else {
                action["beatsPerMinute"].as_f64().unwrap_or_default()
            };
            if !(bpm > 0.0 && (bpm * 3.0).is_finite() && (60.0 / bpm).is_finite()) {
                return Err(format!("第 {floor} 砖的变速 BPM 必须是有效的正数"));
            }
            if *angle == changes.last().unwrap().0 {
                changes.last_mut().unwrap().1 = bpm;
            } else {
                changes.push((*angle, bpm));
            }
        }

        let start = time;
        time += pause * (60.0 / changes[0].1);
        let mut motion = Vec::with_capacity(changes.len());
        for (index, &(angle, speed)) in changes.iter().enumerate() {
            motion.push(Motion {
                time,
                angle,
                bpm: speed,
            });
            let end = changes.get(index + 1).map_or(turn, |&(end, _)| end);
            time += (end - angle) / (speed * 3.0);
        }
        if !time.is_finite() {
            return Err(format!("第 {floor} 砖的时间超出范围"));
        }

        let mut icons = Vec::new();
        if midspin {
            kinds.push("中旋 999");
        }
        if checkpoint {
            icons.push(("Checkpoint", Badge::Checkpoint));
        }
        if !speeds.is_empty() {
            icons.push(("SetSpeed", Badge::Speed(bpm >= initial_bpm)));
        }
        if twirl {
            icons.push(("Twirl", Badge::Twirl));
        }
        if pause > 0.0 {
            icons.push(("Pause", Badge::Pause));
        }
        kinds.extend(icons.iter().map(|&(kind, _)| kind));
        let kind = if kinds.is_empty() {
            "普通砖".into()
        } else {
            kinds.join(" / ")
        };
        steps.push(Step {
            center: [x as f32, y as f32],
            direction,
            incoming,
            heading,
            midspin,
            clockwise,
            turn,
            time: start,
            end: time,
            bpm,
            icon: icons.first().map(|&(_, icon)| icon),
            kind,
            motion,
        });
        let radians = direction.to_radians();
        x += radians.cos();
        y -= radians.sin();
        incoming = direction;
    }
    Ok(steps.into())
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
