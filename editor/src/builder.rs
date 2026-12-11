pub mod assets;
pub mod audio;
pub mod diff;
pub mod font;
pub mod model;
pub mod py_literal;
pub mod tracks;

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use serde_json::{Map, Value, json};
use tempfile::Builder as TempDirBuilder;

use crate::{
    audio::BeatSound,
    project::{EmbeddedAudio, EmbeddedCover},
};
pub use diff::{ArtifactDetail, ArtifactStatus, BinaryMedia, BuildArtifact, DiffLineKind};
use model::{
    BACKGROUND_TIME_STEPS, CHART_SOUND_PREFIX, Chart, TRACK_CHART_BASE, parse_start_map_layout,
    validate_camera_track,
};
use py_literal::{
    WorldInfo, extract_top_level_assignment, format_chart_py, parse_worlds_py, py_value_to_json,
    update_worlds_py,
};

pub const WORLDS_REL: &str = "src/bp/adrb_scripts/common/worlds.py";
pub const CONFIG_REL: &str = "src/bp/adrb_scripts/common/config.py";
pub const CHARTS_DIR_REL: &str = "src/bp/adrb_scripts/lib/charts";
pub const SONGS_DIR_REL: &str = "assets/songs";

pub(crate) fn normalize_crlf(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + text.bytes().filter(|&b| b == b'\n').count());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push_str("\r\n");
            }
            '\n' => out.push_str("\r\n"),
            _ => out.push(ch),
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildStage {
    InstallProject = 0,
    CompileCharts = 1,
    BuildFont = 2,
    BuildCovers = 3,
    BuildTracksAndBg = 4,
    BuildAudioAndPublish = 5,
}

impl BuildStage {
    pub const ALL: [Self; 6] = [
        Self::InstallProject,
        Self::CompileCharts,
        Self::BuildFont,
        Self::BuildCovers,
        Self::BuildTracksAndBg,
        Self::BuildAudioAndPublish,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::InstallProject => "01",
            Self::CompileCharts => "02",
            Self::BuildFont => "03",
            Self::BuildCovers => "04",
            Self::BuildTracksAndBg => "05",
            Self::BuildAudioAndPublish => "06",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::InstallProject => "导出工程",
            Self::CompileCharts => "编译校验",
            Self::BuildFont => "字形图集",
            Self::BuildCovers => "选曲封面",
            Self::BuildTracksAndBg => "轨道与背景",
            Self::BuildAudioAndPublish => "音轨与实装",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::InstallProject => "Export & Config",
            Self::CompileCharts => "Charts & Camera",
            Self::BuildFont => "Font Atlas",
            Self::BuildCovers => "Cover Particles",
            Self::BuildTracksAndBg => "Track & Shader",
            Self::BuildAudioAndPublish => "Vorbis & Publish",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogKind {
    Cmd,
    Info,
    Ok,
    Err,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuildMetricKey {
    Charts,
    Glyphs,
    TrackAtlas,
    AudioClips,
}

#[derive(Clone, Debug)]
pub struct BuildSummary {
    pub total_elapsed: Duration,
    pub total_charts: usize,
    pub total_glyphs: usize,
    pub added_glyphs: usize,
    pub atlas_dimensions: (usize, usize),
    pub encoded_clips: usize,
    pub reused_clips: usize,
    pub removed_clips: usize,
    pub written_files: usize,
    pub artifacts: Vec<BuildArtifact>,
}

#[derive(Clone, Debug)]
pub enum BuildEvent {
    StageStart {
        stage: BuildStage,
        headline: String,
        detail: String,
        progress: f32,
    },
    StageProgress {
        stage: BuildStage,
        detail: String,
        progress: f32,
    },
    StageDone {
        stage: BuildStage,
        elapsed: Duration,
        summary: String,
    },
    Log {
        kind: LogKind,
        text: String,
    },
    Metric {
        key: BuildMetricKey,
        value: String,
    },
    Finished(BuildSummary),
    Failed {
        stage: BuildStage,
        error: String,
    },
}

#[derive(Clone)]
pub struct BuildRequest {
    pub repo_root: PathBuf,
    pub song_id: String,
    pub display_name: String,
    pub world_id: String,
    pub chart_source: Value,
    pub artist: String,
    pub beat_sound: BeatSound,
    pub embedded_audio: Option<EmbeddedAudio>,
    pub embedded_cover: Option<EmbeddedCover>,
    pub cover_source: Option<PathBuf>,
    pub custom_shader: Option<String>,
    pub include_shader: bool,
    pub shader_bg_name: String,
    pub rebuild_all_audio: bool,
}

impl BuildRequest {
    fn baked_beat_sound(&self, chart: &Chart) -> Option<BeatSound> {
        match self.beat_sound {
            BeatSound::Default | BeatSound::Off => None,
            sound if chart.id == self.song_id => Some(sound),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct RepoBuildContext {
    pub repo_root: PathBuf,
    pub worlds: Vec<WorldInfo>,
    pub total_registered_charts: usize,
    pub registered_modules: BTreeMap<String, String>,
    pub existing_backgrounds: BTreeMap<String, (String, f64)>,
}

impl RepoBuildContext {
    pub fn world_index_for_module(&self, module_path: &str) -> Option<usize> {
        let world_id = self.registered_modules.get(module_path)?;
        self.worlds.iter().position(|w| &w.id == world_id)
    }

    pub fn is_module_registered(&self, module_path: &str) -> bool {
        self.registered_modules.contains_key(module_path)
    }

    pub fn cover_path_for_id(&self, song_id: &str) -> Option<PathBuf> {
        let trimmed = song_id.trim();
        if trimmed.is_empty() {
            return None;
        }
        let path = self
            .repo_root
            .join("src/rp")
            .join(assets::COVER_TEXTURES_REL)
            .join(format!("{trimmed}.png"));
        path.is_file().then_some(path)
    }

    pub fn song_ogg_path_for_id(&self, song_id: &str) -> Option<PathBuf> {
        let trimmed = song_id.trim();
        if trimmed.is_empty() {
            return None;
        }
        let path = self
            .repo_root
            .join(SONGS_DIR_REL)
            .join(format!("{trimmed}.ogg"));
        path.is_file().then_some(path)
    }
}

pub fn load_available_worlds() -> Vec<WorldInfo> {
    let candidates = [
        crate::resources::locate_repository_root().map(|root| root.join(WORLDS_REL)),
        crate::resources::resolve_runtime()
            .ok()
            .map(|rt| rt.root.join(WORLDS_REL)),
    ];
    for path in candidates.into_iter().flatten() {
        if path.is_file()
            && let Ok(src) = fs::read_to_string(&path)
            && let Ok((_, worlds)) = parse_worlds_py(&src)
        {
            return worlds;
        }
    }
    Vec::new()
}

pub fn resolve_world_display_name(world_id: &str, worlds: &[WorldInfo]) -> String {
    let trimmed = world_id.trim();
    if trimmed.is_empty() {
        return "—".to_owned();
    }
    worlds
        .iter()
        .find(|w| w.id == trimmed)
        .map(|w| w.name.clone())
        .unwrap_or_else(|| trimmed.to_owned())
}

pub fn add_world_to_repo(world_id: &str, world_name: &str) -> Result<Vec<WorldInfo>, String> {
    let id = world_id.trim();
    let name = world_name.trim();
    if name.is_empty() {
        return Err("请输入世界名称".into());
    }
    if name.contains('\n') || name.contains('\r') {
        return Err("世界名称不能包含换行符".into());
    }
    if id.is_empty() || !is_valid_identifier(id) {
        return Err("世界 ID 须以小写英文字母开头，仅含小写字母、数字和下划线".into());
    }
    let repo_root = crate::resources::locate_repository_root()
        .ok_or_else(|| "未定位到项目仓库根目录，无法写入 worlds.py".to_owned())?;
    let worlds_path = repo_root.join(WORLDS_REL);
    let src =
        fs::read_to_string(&worlds_path).map_err(|e| format!("读取 worlds.py 失败：{e}"))?;
    let updated = py_literal::append_world_to_worlds_py(&src, id, name)?;
    fs::write(&worlds_path, &updated).map_err(|e| format!("写入 worlds.py 失败：{e}"))?;
    let (_, worlds) = parse_worlds_py(&updated)?;
    Ok(worlds)
}

fn read_chart_background(chart_file: &Path) -> Option<(String, f64)> {
    let src = fs::read_to_string(chart_file).ok()?;
    let chart_val = extract_top_level_assignment(&src, "CHART").ok()?;
    let json = py_value_to_json(&chart_val);
    let pair = json.get("settings")?.get("background")?.as_array()?;
    if pair.len() != 2 {
        return None;
    }
    let name = pair[0].as_str()?;
    let duration = pair[1].as_f64()?;
    if !is_valid_identifier(name) || !duration.is_finite() || duration <= 0.0 {
        return None;
    }
    Some((name.to_owned(), duration))
}

pub fn inspect_repo_for_project(repo_root: &Path) -> Result<RepoBuildContext, String> {
    let worlds_src = fs::read_to_string(repo_root.join(WORLDS_REL))
        .map_err(|e| format!("读取 worlds.py 失败：{e}"))?;
    let (_, worlds) = parse_worlds_py(&worlds_src)?;
    let mut registered_modules = BTreeMap::new();
    let mut unique_paths = BTreeSet::new();
    for world in &worlds {
        for (_, path) in &world.charts {
            registered_modules.insert(path.clone(), world.id.clone());
            unique_paths.insert(path.clone());
        }
    }

    let mut existing_backgrounds = BTreeMap::new();
    for path in &unique_paths {
        if let Some(stem) = path.rsplit('.').next()
            && is_valid_identifier(stem)
        {
            let chart_file = repo_root.join(CHARTS_DIR_REL).join(format!("{stem}.py"));
            if let Some(bg) = read_chart_background(&chart_file) {
                existing_backgrounds.insert(path.clone(), bg);
            }
        }
    }

    Ok(RepoBuildContext {
        repo_root: repo_root.to_path_buf(),
        worlds,
        total_registered_charts: unique_paths.len(),
        registered_modules,
        existing_backgrounds,
    })
}

pub fn is_valid_identifier(id: &str) -> bool {
    assets::is_valid_shader_name(id)
}

pub fn suggest_song_id(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_underscore = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_underscore = false;
        } else if !prev_underscore && !out.is_empty() {
            out.push('_');
            prev_underscore = true;
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        return "custom_chart".to_owned();
    }
    if trimmed.starts_with(|c: char| c.is_ascii_digit()) {
        format!("song_{trimmed}")
    } else {
        trimmed.to_owned()
    }
}

fn prepare_chart_for_export(
    source: &Value,
    artist: &str,
    song_id: &str,
    background: Option<(&str, f64)>,
) -> Result<(Value, Chart), String> {
    let mut obj = source
        .as_object()
        .ok_or("谱面根节点必须是 JSON 对象")?
        .clone();

    let mut settings = obj
        .get("settings")
        .and_then(Value::as_object)
        .ok_or("谱面缺少 settings 对象")?
        .clone();

    let trimmed_artist = artist.trim();
    if !trimmed_artist.is_empty() {
        settings.insert("artist".into(), Value::String(trimmed_artist.to_owned()));
    }
    if let Some((bg_name, duration)) = background {
        settings.insert("background".into(), json!([bg_name, duration]));
    }
    settings.remove("song_filename");
    settings.remove("audio_segments");
    settings.remove("audio_segment_timing");
    settings.remove("note_count");

    // 临时用占位 song_filename 编译，取得准确的 note_count、first_step 与 checkpoints。
    let mut probe_settings = settings.clone();
    probe_settings.insert("song_filename".into(), json!(format!("{song_id}.ogg")));
    let mut probe_data = obj.clone();
    probe_data.insert("settings".into(), Value::Object(probe_settings));

    let module_path = format!("adrb_scripts.lib.charts.{song_id}");
    let probe_chart = Chart::compile(&module_path, &Value::Object(probe_data))?;
    if probe_chart.has_camera {
        validate_camera_track(&probe_chart)?;
    }

    let segments: Vec<Value> = probe_chart
        .music
        .iter()
        .map(|(step, _, sound)| json!([step, sound]))
        .collect();
    settings.insert("note_count".into(), json!(probe_chart.note_count));
    settings.insert("audio_segment_timing".into(), json!("entry"));
    settings.insert("audio_segments".into(), Value::Array(segments));

    obj.insert("settings".into(), Value::Object(settings));
    let export_value = Value::Object(obj);
    let compiled = Chart::compile(&module_path, &export_value)?;
    Ok((export_value, compiled))
}

fn collect_files_recursive(base: &Path, dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), String> {
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(dir).map_err(|e| format!("遍历暂存目录失败：{e}"))? {
        let entry = entry.map_err(|e| format!("读取暂存项失败：{e}"))?;
        let path = entry.path();
        if path.is_dir() {
            collect_files_recursive(base, &path, out)?;
        } else if path.is_file() {
            let rel = path
                .strip_prefix(base)
                .map_err(|e| format!("计算相对路径失败：{e}"))?
                .to_path_buf();
            out.push(rel);
        }
    }
    Ok(())
}

fn replace_file(src: &Path, dst: &Path) -> Result<(), String> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("创建目标目录 {} 失败：{e}", parent.display()))?;
    }
    if fs::rename(src, dst).is_ok() {
        return Ok(());
    }
    fs::copy(src, dst)
        .map_err(|e| format!("写入文件 {} 失败：{e}", dst.display()))?;
    let _ = fs::remove_file(src);
    Ok(())
}

struct CompiledStage2 {
    worlds: Vec<WorldInfo>,
    world_ids: Vec<String>,
    start_map: model::StartMapLayout,
    charts: BTreeMap<String, Chart>,
    track_paths: Vec<String>,
    screen_range: f64,
}

fn stage_export_project(
    request: &BuildRequest,
    stage_root: &Path,
    dry_run: bool,
    emit: &mut dyn FnMut(BuildEvent),
) -> Result<Vec<BuildArtifact>, String> {
    let repo_root = &request.repo_root;
    if !is_valid_identifier(&request.song_id) {
        return Err("曲目模块名须以小写字母开头，只含小写字母、数字和下划线".into());
    }
    let display_name = request.display_name.trim();
    if display_name.is_empty() {
        return Err("显示曲名不能为空".into());
    }

    let module_path = format!("adrb_scripts.lib.charts.{}", request.song_id);
    let mut planned_artifacts = Vec::new();

    // 1.1 准备原曲 OGG 到暂存区 assets/songs/<song_id>.ogg
    let song_rel = PathBuf::from(SONGS_DIR_REL).join(format!("{}.ogg", request.song_id));
    let staged_song = stage_root.join(&song_rel);
    let repo_song = repo_root.join(&song_rel);

    let (song_frames, song_rate) = if let Some(embedded) = &request.embedded_audio {
        emit(BuildEvent::StageProgress {
            stage: BuildStage::InstallProject,
            detail: format!("准备音源 {}（{}）", song_rel.display(), embedded.meta.format),
            progress: 8.0,
        });
        if dry_run {
            let (frames, rate) = if request.include_shader {
                let pcm = audio::decode_audio_bytes(&embedded.bytes, &embedded.meta.filename)?;
                (pcm.frames, pcm.sample_rate)
            } else {
                (0, 0)
            };
            if embedded.meta.format.eq_ignore_ascii_case("ogg") {
                if let Some(parent) = staged_song.parent() {
                    fs::create_dir_all(parent).map_err(|e| format!("创建音源目录失败：{e}"))?;
                }
                fs::write(&staged_song, &embedded.bytes)
                    .map_err(|e| format!("写入暂存原曲 OGG 失败：{e}"))?;
            } else {
                let fmt = if embedded.meta.format.is_empty() {
                    "AUDIO".to_owned()
                } else {
                    embedded.meta.format.to_ascii_uppercase()
                };
                planned_artifacts.push(diff::inspect_planned_binary_artifact(
                    &song_rel,
                    &repo_song,
                    format!("构建时由 {fmt} 自动转码为 OGG"),
                ));
            }
            (frames, rate)
        } else {
            let (frames, rate) =
                audio::write_source_ogg(&embedded.bytes, &embedded.meta.format, &staged_song)?;
            emit(BuildEvent::Log {
                kind: LogKind::Info,
                text: format!(
                    "[audio] 导出原曲 {} ({} frames @ {} Hz)",
                    song_rel.display(),
                    frames,
                    rate
                ),
            });
            (frames, rate)
        }
    } else if repo_song.is_file() {
        emit(BuildEvent::Log {
            kind: LogKind::Info,
            text: format!("[audio] 复用仓库已有原曲 {}", song_rel.display()),
        });
        if request.include_shader {
            let pcm = audio::decode_audio_file(&repo_song)?;
            (pcm.frames, pcm.sample_rate)
        } else {
            (0, 0)
        }
    } else {
        return Err(format!("工程未嵌入音频且仓库缺少 {}", repo_song.display()));
    };

    // 1.2 可选写入自定义背景着色器并确定谱面 background 字段
    let chart_rel = PathBuf::from(CHARTS_DIR_REL).join(format!("{}.py", request.song_id));
    let export_background = if request.include_shader {
        let shader_code = request
            .custom_shader
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or("已勾选实装自定义背景着色器，但代码为空")?;
        let bg_name = request.shader_bg_name.trim();
        if !is_valid_identifier(bg_name) {
            return Err(format!(
                "背景着色器标识 \"{bg_name}\" 须以小写字母开头，只含小写字母、数字和下划线"
            ));
        }
        if song_rate == 0 || song_frames == 0 {
            return Err("无法确定原曲采样时长，不能注册背景着色器".into());
        }
        let expected_fn = format!("drawBackground_{bg_name}");
        let entry = crate::preview::shader::find_background_entry(shader_code)
            .ok_or("自定义背景着色器未定义 drawBackground_<名称> 入口函数")?;
        let mut normalized_shader = normalize_crlf(shader_code);
        if entry.display_name() != expected_fn {
            normalized_shader = normalized_shader.replacen(entry.display_name(), &expected_fn, 1);
        }
        if !normalized_shader.ends_with("\r\n") {
            normalized_shader.push_str("\r\n");
        }
        let shader_rel = PathBuf::from("src/rp/shaders/glsl").join(format!("adrb_bg_{bg_name}.h"));
        let staged_shader = stage_root.join(&shader_rel);
        if let Some(parent) = staged_shader.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("创建着色器目录失败：{e}"))?;
        }
        fs::write(&staged_shader, normalized_shader)
            .map_err(|e| format!("写入背景着色器失败：{e}"))?;

        let duration = song_frames as f64 / f64::from(song_rate);
        emit(BuildEvent::Log {
            kind: LogKind::Ok,
            text: format!(
                "[shader] 写入 {} 并绑定 {}（{song_frames} / {song_rate}.0 s）",
                shader_rel.display(),
                expected_fn
            ),
        });
        Some((bg_name.to_owned(), duration))
    } else if request
        .chart_source
        .get("settings")
        .and_then(|s| s.get("background"))
        .is_some_and(|v| !v.is_null())
    {
        None
    } else {
        read_chart_background(&repo_root.join(&chart_rel))
    };

    // 1.3 导出 Python 谱面到暂存区
    let bg_ref = export_background
        .as_ref()
        .map(|(name, dur)| (name.as_str(), *dur));
    let (export_data, compiled_chart) =
        prepare_chart_for_export(&request.chart_source, &request.artist, &request.song_id, bg_ref)?;
    let chart_py = format_chart_py(&export_data)?;
    let staged_chart = stage_root.join(&chart_rel);
    if let Some(parent) = staged_chart.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建谱面目录失败：{e}"))?;
    }
    fs::write(&staged_chart, chart_py).map_err(|e| format!("写入导出谱面失败：{e}"))?;
    emit(BuildEvent::Log {
        kind: LogKind::Ok,
        text: format!(
            "[export] {}（{} 砖，{} 恢复入口）",
            chart_rel.display(),
            compiled_chart.length,
            compiled_chart.music.len()
        ),
    });

    // 1.4 更新 worlds.py 到暂存区
    let worlds_src = fs::read_to_string(repo_root.join(WORLDS_REL))
        .map_err(|e| format!("读取 worlds.py 失败：{e}"))?;
    let updated_worlds =
        update_worlds_py(&worlds_src, &request.world_id, display_name, &module_path)?;
    let staged_worlds = stage_root.join(WORLDS_REL);
    if let Some(parent) = staged_worlds.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建 worlds 目录失败：{e}"))?;
    }
    fs::write(&staged_worlds, updated_worlds)
        .map_err(|e| format!("写入暂存 worlds.py 失败：{e}"))?;
    emit(BuildEvent::Log {
        kind: LogKind::Info,
        text: format!("[worlds] 登记曲目 \"{display_name}\" -> 世界 {}", request.world_id),
    });

    // 1.5 复制可选封面 PNG 到暂存区（统一使用曲目英文标识命名）
    let cover_rel = PathBuf::from("src/rp")
        .join(assets::COVER_TEXTURES_REL)
        .join(format!("{}.png", request.song_id));
    if let Some(cover_src) = &request.cover_source {
        let staged_cover = stage_root.join(&cover_rel);
        if let Some(parent) = staged_cover.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("创建封面目录失败：{e}"))?;
        }
        let img = image::ImageReader::open(cover_src)
            .map_err(|e| format!("读取封面文件失败（{}）：{e}", cover_src.display()))?
            .decode()
            .map_err(|e| format!("解码封面图片失败（{}）：{e}", cover_src.display()))?;
        if cover_src
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("png"))
        {
            fs::copy(cover_src, &staged_cover).map_err(|e| format!("复制封面 PNG 失败：{e}"))?;
        } else {
            img.save_with_format(&staged_cover, image::ImageFormat::Png)
                .map_err(|e| format!("转换并保存封面 PNG 失败：{e}"))?;
        }
        emit(BuildEvent::Log {
            kind: LogKind::Info,
            text: format!("[cover] 导出封面 {}", cover_rel.display()),
        });
    } else if let Some(embedded_cover) = &request.embedded_cover {
        let staged_cover = stage_root.join(&cover_rel);
        if let Some(parent) = staged_cover.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("创建封面目录失败：{e}"))?;
        }
        fs::write(&staged_cover, &embedded_cover.bytes)
            .map_err(|e| format!("写入工程内嵌封面 PNG 失败：{e}"))?;
        emit(BuildEvent::Log {
            kind: LogKind::Info,
            text: format!(
                "[cover] 导出工程内嵌封面 {} ({})",
                cover_rel.display(),
                embedded_cover.meta.filename
            ),
        });
    } else if !repo_root.join(&cover_rel).is_file() {
        return Err(format!("缺少选曲封面图片：{}", repo_root.join(&cover_rel).display()));
    }

    Ok(planned_artifacts)
}

fn stage_compile_charts(
    repo_root: &Path,
    stage_root: &Path,
    current_module_path: &str,
    emit: &mut dyn FnMut(BuildEvent),
) -> Result<CompiledStage2, String> {
    let worlds_path = stage_root.join(WORLDS_REL);
    let worlds_src =
        fs::read_to_string(&worlds_path).map_err(|e| format!("读取暂存 worlds.py 失败：{e}"))?;
    let (layout_lines, worlds) = parse_worlds_py(&worlds_src)?;

    let world_ids: Vec<String> = worlds.iter().map(|w| w.id.clone()).collect();
    let unique_worlds: BTreeSet<&str> = world_ids.iter().map(String::as_str).collect();
    if unique_worlds.len() != world_ids.len() {
        return Err("worlds.py contains duplicated world ids".into());
    }
    let start_map = parse_start_map_layout(&layout_lines, &world_ids)?;

    let mut charts = BTreeMap::new();
    let total_entries: usize = worlds.iter().map(|w| w.charts.len()).sum();
    let mut idx = 0usize;
    for world in &worlds {
        for (name, path) in &world.charts {
            idx += 1;
            if name.is_empty() || !path.starts_with("adrb_scripts.lib.charts.") {
                return Err(format!("world {}: invalid chart entry {path}", world.id));
            }
            let stem = path.rsplit('.').next().unwrap();
            if !is_valid_identifier(stem) {
                return Err(format!("world {}: invalid chart module {path}", world.id));
            }
            if !charts.contains_key(path) {
                emit(BuildEvent::StageProgress {
                    stage: BuildStage::CompileCharts,
                    detail: format!("加载谱面 ({idx}/{total_entries}) · {stem}"),
                    progress: 16.0 + (idx as f32 / total_entries.max(1) as f32) * 14.0,
                });
                let rel = PathBuf::from(CHARTS_DIR_REL).join(format!("{stem}.py"));
                let chart_file = if stage_root.join(&rel).is_file() {
                    stage_root.join(&rel)
                } else {
                    repo_root.join(&rel)
                };
                let src = fs::read_to_string(&chart_file)
                    .map_err(|e| format!("读取谱面 {} 失败：{e}", chart_file.display()))?;
                let chart_val = extract_top_level_assignment(&src, "CHART")?;
                let chart = Chart::compile(path, &py_value_to_json(&chart_val))?;
                if path == current_module_path && chart.has_camera {
                    validate_camera_track(&chart)?;
                }
                charts.insert(path.clone(), chart);
            }
        }
    }

    let track_paths = tracks::collect_track_paths(&worlds);
    if track_paths.len() >= TRACK_CHART_BASE {
        return Err(format!(
            "曲目总数（{}）超出轨道时钟字上限（{}）",
            track_paths.len(),
            TRACK_CHART_BASE - 1
        ));
    }

    let screen_range = fs::read_to_string(repo_root.join(CONFIG_REL))
        .ok()
        .and_then(|src| extract_top_level_assignment(&src, "SCREEN_RANGE").ok())
        .and_then(|v| v.as_f64())
        .unwrap_or(audio::DEFAULT_SCREEN_RANGE);

    Ok(CompiledStage2 {
        worlds,
        world_ids,
        start_map,
        charts,
        track_paths,
        screen_range,
    })
}

fn load_sound_definitions(rp_root: &Path) -> Result<(Map<String, Value>, Map<String, Value>, Map<String, Value>), String> {
    let defs_file = rp_root.join(audio::DEFINITIONS_REL);
    let raw = fs::read_to_string(&defs_file)
        .map_err(|e| format!("读取 sound_definitions.json 失败：{e}"))?;
    let val: Value = serde_json::from_str(&raw)
        .map_err(|e| format!("解析 sound_definitions.json 失败：{e}"))?;
    let definitions_root = val
        .as_object()
        .cloned()
        .ok_or_else(|| "sound_definitions.json 根节点必须是对象".to_owned())?;
    let registered_map = definitions_root
        .get("sound_definitions")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let mut base_defs = Map::new();
    for (name, entry) in &registered_map {
        if !name.starts_with(CHART_SOUND_PREFIX) {
            base_defs.insert(name.clone(), entry.clone());
        }
    }
    Ok((definitions_root, registered_map, base_defs))
}

fn obsolete_clip_paths(
    repo_root: &Path,
    registered_map: &Map<String, Value>,
    final_sound_defs: &Map<String, Value>,
) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for name in registered_map.keys() {
        if !final_sound_defs.contains_key(name)
            && let Some(rest) = name.strip_prefix(CHART_SOUND_PREFIX)
            && let Some((chart_id, floor)) = rest.split_once('.')
            && is_valid_identifier(chart_id)
            && !floor.is_empty()
            && floor.bytes().all(|b| b.is_ascii_digit())
        {
            let rel = PathBuf::from("src/rp")
                .join(audio::SOUND_DIR_REL)
                .join(chart_id)
                .join(format!("{floor}.ogg"));
            if repo_root.join(&rel).is_file() {
                paths.push(rel);
            }
        }
    }
    paths
}

/// 在独立临时目录无副作用地预计算完整构建产物与差异列表（不写入、不修改或删除仓库文件）。
pub fn preview_build(request: BuildRequest) -> Result<Vec<BuildArtifact>, String> {
    let repo_root = &request.repo_root;
    let rp_root = repo_root.join("src/rp");
    let temp_root = repo_root.join(".tmp");
    fs::create_dir_all(&temp_root).map_err(|e| format!("创建 .tmp 目录失败：{e}"))?;
    let staging = TempDirBuilder::new()
        .prefix("chart-preview-")
        .tempdir_in(&temp_root)
        .map_err(|e| format!("创建预览暂存目录失败：{e}"))?;
    let stage_root = staging.path();
    let stage_src = stage_root.join("src");
    let stage_rp = stage_src.join("rp");

    let current_module_path = format!("adrb_scripts.lib.charts.{}", request.song_id);
    let mut noop = |_| {};
    let mut planned_artifacts = stage_export_project(&request, stage_root, true, &mut noop)?;
    let stage2 = stage_compile_charts(repo_root, stage_root, &current_module_path, &mut noop)?;

    let _ = font::build_font(
        repo_root,
        &stage2.worlds,
        &stage2.charts,
        &repo_root.join("src"),
        &stage_src,
    )?;
    let _ = assets::build_song_cover_particle(&request.song_id, &rp_root, &stage_rp)?;

    let track_numbers: BTreeMap<String, usize> = stage2
        .track_paths
        .iter()
        .enumerate()
        .map(|(i, p)| (p.clone(), i + 1))
        .collect();
    let _ = tracks::build_tracks(
        &stage2.track_paths,
        &stage2.charts,
        &stage2.world_ids,
        &stage2.start_map,
        &stage_rp,
    )?;
    let _ = assets::build_backgrounds(
        &stage2.charts,
        &track_numbers,
        BACKGROUND_TIME_STEPS,
        &rp_root,
        &stage_rp,
    )?;

    let (mut definitions_root, registered_map, base_defs) = load_sound_definitions(&rp_root)?;
    let mut generated_defs: BTreeMap<String, Value> = BTreeMap::new();
    for (path, chart) in &stage2.charts {
        if !request.rebuild_all_audio && chart.id != request.song_id {
            continue;
        }
        let mut starts: BTreeSet<usize> = chart.checkpoints.clone();
        starts.insert(chart.first_step);
        let sounds: Vec<&str> = chart
            .music
            .iter()
            .filter(|(step, _, _)| starts.contains(step))
            .map(|(_, _, s)| s.as_str())
            .collect();

        if !chart.source_music.is_empty()
            || sounds.iter().any(|s| s.starts_with(CHART_SOUND_PREFIX))
        {
            let (defs, outputs) = audio::audio_definitions(chart, stage2.screen_range)?;
            let source_name = if chart.source_music.is_empty() {
                format!("{}.ogg", chart.id)
            } else {
                chart.source_music.clone()
            };
            let staged_source = stage_root.join(SONGS_DIR_REL).join(&source_name);
            let repo_source = repo_root.join(SONGS_DIR_REL).join(&source_name);
            let has_embedded_source =
                chart.id == request.song_id && request.embedded_audio.is_some();
            if !staged_source.is_file() && !repo_source.is_file() && !has_embedded_source {
                return Err(format!("找不到曲目原曲音频：{}", repo_source.display()));
            }
            let audio_note = request.baked_beat_sound(chart).map_or_else(
                || "构建时编码 48 kHz / 96 kbps Vorbis OGG".to_owned(),
                |sound| {
                    format!(
                        "构建时混入{}打拍声并编码 48 kHz / 96 kbps Vorbis OGG",
                        sound.label()
                    )
                },
            );
            for rel in &outputs {
                let full_rel = PathBuf::from("src/rp").join(rel);
                let old_file = repo_root.join(&full_rel);
                planned_artifacts.push(diff::inspect_planned_binary_artifact(
                    &full_rel,
                    &old_file,
                    audio_note.clone(),
                ));
            }
            generated_defs.extend(defs);
        } else {
            for sound in sounds {
                if !base_defs.contains_key(sound) {
                    return Err(format!("{path}: unregistered sound {sound}"));
                }
            }
        }
    }

    let mut final_sound_defs = if request.rebuild_all_audio {
        base_defs
    } else {
        let current_prefix = format!("{CHART_SOUND_PREFIX}{}.", request.song_id);
        let mut preserved = Map::new();
        for (k, v) in &registered_map {
            if !k.starts_with(&current_prefix) {
                preserved.insert(k.clone(), v.clone());
            }
        }
        preserved
    };
    for (k, v) in generated_defs {
        final_sound_defs.insert(k, v);
    }
    if final_sound_defs != registered_map {
        definitions_root.insert("sound_definitions".into(), Value::Object(final_sound_defs.clone()));
        let serialized = audio::serialize_sound_definitions(&definitions_root)?;
        let staged_defs = stage_rp.join(audio::DEFINITIONS_REL);
        if let Some(parent) = staged_defs.parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(&staged_defs, serialized)
            .map_err(|e| format!("写入暂存 sound_definitions.json 失败：{e}"))?;
    }

    let mut staged_files = Vec::new();
    collect_files_recursive(stage_root, stage_root, &mut staged_files)?;
    staged_files.sort();
    let mut artifacts = Vec::with_capacity(staged_files.len() + planned_artifacts.len());
    for rel in &staged_files {
        artifacts.push(diff::inspect_staged_artifact(
            rel,
            &repo_root.join(rel),
            &stage_root.join(rel),
        ));
    }
    artifacts.extend(planned_artifacts);
    for obsolete_rel in obsolete_clip_paths(repo_root, &registered_map, &final_sound_defs) {
        artifacts.push(diff::inspect_removed_artifact(
            &obsolete_rel,
            &repo_root.join(&obsolete_rel),
        ));
    }
    diff::sort_artifacts(&mut artifacts);
    Ok(artifacts)
}

/// 完整事务化构建与游戏实装管线（完全以纯 Rust 替代四个 Python 构建脚本）。
pub fn run_build(request: BuildRequest, mut emit: impl FnMut(BuildEvent)) -> Result<BuildSummary, String> {
    let build_start = Instant::now();
    let repo_root = &request.repo_root;
    let rp_root = repo_root.join("src/rp");

    let temp_root = repo_root.join(".tmp");
    fs::create_dir_all(&temp_root).map_err(|e| format!("创建 .tmp 目录失败：{e}"))?;
    let staging = TempDirBuilder::new()
        .prefix("chart-build-")
        .tempdir_in(&temp_root)
        .map_err(|e| format!("创建构建暂存目录失败：{e}"))?;
    let stage_root = staging.path();
    let stage_src = stage_root.join("src");
    let stage_rp = stage_src.join("rp");

    emit(BuildEvent::Log {
        kind: LogKind::Cmd,
        text: format!(
            "adrb-build --song-id {} --world {} {}",
            request.song_id,
            request.world_id,
            if request.rebuild_all_audio {
                "--rebuild-all-audio"
            } else {
                "--incremental-audio"
            }
        ),
    });

    // ---------------- Stage 1: Export Project ----------------
    let t1 = Instant::now();
    emit(BuildEvent::StageStart {
        stage: BuildStage::InstallProject,
        headline: "正在导出当前谱面与工程配置".into(),
        detail: format!("target: adrb_scripts.lib.charts.{}", request.song_id),
        progress: 4.0,
    });
    if let Err(error) = stage_export_project(&request, stage_root, false, &mut emit) {
        emit(BuildEvent::Failed {
            stage: BuildStage::InstallProject,
            error: error.clone(),
        });
        return Err(error);
    }
    emit(BuildEvent::StageDone {
        stage: BuildStage::InstallProject,
        elapsed: t1.elapsed(),
        summary: format!("已暂存 {}", request.song_id),
    });

    // ---------------- Stage 2: Compile Charts ----------------
    let t2 = Instant::now();
    let current_module_path = format!("adrb_scripts.lib.charts.{}", request.song_id);
    emit(BuildEvent::StageStart {
        stage: BuildStage::CompileCharts,
        headline: "正在加载曲目并校验当前谱面".into(),
        detail: format!("校验 {} 并读取已登记曲目用于合并图集", request.song_id),
        progress: 16.0,
    });

    let CompiledStage2 {
        worlds,
        world_ids,
        start_map,
        charts,
        track_paths,
        screen_range,
    } = match stage_compile_charts(repo_root, stage_root, &current_module_path, &mut emit) {
        Ok(v) => v,
        Err(error) => {
            emit(BuildEvent::Failed {
                stage: BuildStage::CompileCharts,
                error: error.clone(),
            });
            return Err(error);
        }
    };

    emit(BuildEvent::Metric {
        key: BuildMetricKey::Charts,
        value: format!("{} 首", charts.len()),
    });
    emit(BuildEvent::Log {
        kind: LogKind::Ok,
        text: format!(
            "[compile] 当前谱面 {} 校验通过（共载入 {} 首曲目）",
            request.song_id,
            charts.len()
        ),
    });
    emit(BuildEvent::StageDone {
        stage: BuildStage::CompileCharts,
        elapsed: t2.elapsed(),
        summary: format!("{} 校验通过", request.song_id),
    });

    // ---------------- Stage 3: Font Atlas ----------------
    let t3 = Instant::now();
    emit(BuildEvent::StageStart {
        stage: BuildStage::BuildFont,
        headline: "正在增量构建共用字形图集".into(),
        detail: "检查 TerrarumSansBitmap 字形缓存与光栅化缺失字符".into(),
        progress: 34.0,
    });
    let font_info = match font::build_font(repo_root, &worlds, &charts, &repo_root.join("src"), &stage_src) {
        Ok(info) => info,
        Err(error) => {
            emit(BuildEvent::Failed {
                stage: BuildStage::BuildFont,
                error: error.clone(),
            });
            return Err(error);
        }
    };
    emit(BuildEvent::Metric {
        key: BuildMetricKey::Glyphs,
        value: format!("{} (+{})", font_info.total_glyphs, font_info.added_glyphs),
    });
    emit(BuildEvent::Log {
        kind: LogKind::Ok,
        text: format!(
            "[font] 字形总数 {}，新增 {}，复用缓存={}",
            font_info.total_glyphs, font_info.added_glyphs, font_info.used_cache
        ),
    });
    emit(BuildEvent::StageDone {
        stage: BuildStage::BuildFont,
        elapsed: t3.elapsed(),
        summary: if font_info.added_glyphs > 0 {
            format!("新增 {} 个字形", font_info.added_glyphs)
        } else {
            format!("命中缓存 ({})", font_info.total_glyphs)
        },
    });

    // ---------------- Stage 4: Song Cover Particle ----------------
    let t4 = Instant::now();
    emit(BuildEvent::StageStart {
        stage: BuildStage::BuildCovers,
        headline: "正在生成当前曲目封面粒子定义".into(),
        detail: format!(
            "为 {} 生成 song_cover/{}.particle.json",
            request.song_id, request.song_id
        ),
        progress: 46.0,
    });
    let cover_particle = match assets::build_song_cover_particle(&request.song_id, &rp_root, &stage_rp) {
        Ok(path) => path,
        Err(error) => {
            emit(BuildEvent::Failed {
                stage: BuildStage::BuildCovers,
                error: error.clone(),
            });
            return Err(error);
        }
    };
    emit(BuildEvent::Log {
        kind: LogKind::Ok,
        text: format!("[covers] 生成封面粒子定义 {}", cover_particle.display()),
    });
    emit(BuildEvent::StageDone {
        stage: BuildStage::BuildCovers,
        elapsed: t4.elapsed(),
        summary: format!("{}.particle.json", request.song_id),
    });

    // ---------------- Stage 5: Track Atlas & Background Dispatch ----------------
    let t5 = Instant::now();
    emit(BuildEvent::StageStart {
        stage: BuildStage::BuildTracksAndBg,
        headline: "正在烘焙全轨道数据图集与背景分发".into(),
        detail: "编码地砖姿态、空间哈希桶、特效补间与 adrb_backgrounds.h".into(),
        progress: 56.0,
    });
    let track_numbers: BTreeMap<String, usize> = track_paths
        .iter()
        .enumerate()
        .map(|(i, p)| (p.clone(), i + 1))
        .collect();
    let tracks_info =
        match tracks::build_tracks(&track_paths, &charts, &world_ids, &start_map, &stage_rp) {
            Ok(info) => info,
            Err(error) => {
                emit(BuildEvent::Failed {
                    stage: BuildStage::BuildTracksAndBg,
                    error: error.clone(),
                });
                return Err(error);
            }
        };
    if let Err(error) = assets::build_backgrounds(
        &charts,
        &track_numbers,
        BACKGROUND_TIME_STEPS,
        &rp_root,
        &stage_rp,
    ) {
        emit(BuildEvent::Failed {
            stage: BuildStage::BuildTracksAndBg,
            error: error.clone(),
        });
        return Err(error);
    }
    emit(BuildEvent::Metric {
        key: BuildMetricKey::TrackAtlas,
        value: format!("{}×{}", tracks_info.atlas_width, tracks_info.atlas_height),
    });
    emit(BuildEvent::Log {
        kind: LogKind::Ok,
        text: format!(
            "[tracks] 烘焙图集 {}×{}（{} texels，probes={}，cell_tiles={}，tweens={}）",
            tracks_info.atlas_width,
            tracks_info.atlas_height,
            tracks_info.texel_count,
            tracks_info.max_probes,
            tracks_info.max_tiles,
            tracks_info.max_tweens
        ),
    });
    emit(BuildEvent::StageDone {
        stage: BuildStage::BuildTracksAndBg,
        elapsed: t5.elapsed(),
        summary: format!("{}×{}", tracks_info.atlas_width, tracks_info.atlas_height),
    });

    // ---------------- Stage 6: Resume Audio & Atomic Publish ----------------
    let t6 = Instant::now();
    emit(BuildEvent::StageStart {
        stage: BuildStage::BuildAudioAndPublish,
        headline: "正在编码 96 kbps 恢复音轨并实装到游戏".into(),
        detail: "准备检查点音轨计划…".into(),
        progress: 68.0,
    });

    let count_audio_path = repo_root.join(audio::COUNT_AUDIO_REL);
    let (mut definitions_root, registered_map, base_defs) =
        load_sound_definitions(&rp_root).map_err(|error| {
            emit(BuildEvent::Failed {
                stage: BuildStage::BuildAudioAndPublish,
                error: error.clone(),
            });
            error
        })?;

    let mut generated_defs: BTreeMap<String, Value> = BTreeMap::new();
    let mut encoded_clips = 0usize;
    let reused_clips = 0usize;

    let target_charts: Vec<(&String, &Chart)> = charts
        .iter()
        .filter(|(_, chart)| request.rebuild_all_audio || chart.id == request.song_id)
        .collect();
    let total_targets = target_charts.len().max(1);
    for (chart_idx, (path, chart)) in target_charts.into_iter().enumerate() {
        let mut starts: BTreeSet<usize> = chart.checkpoints.clone();
        starts.insert(chart.first_step);
        let sounds: Vec<&str> = chart
            .music
            .iter()
            .filter(|(step, _, _)| starts.contains(step))
            .map(|(_, _, s)| s.as_str())
            .collect();

        if !chart.source_music.is_empty()
            || sounds.iter().any(|s| s.starts_with(CHART_SOUND_PREFIX))
        {
            let (defs, _outputs) = match audio::audio_definitions(chart, screen_range) {
                Ok(v) => v,
                Err(error) => {
                    emit(BuildEvent::Failed {
                        stage: BuildStage::BuildAudioAndPublish,
                        error: error.clone(),
                    });
                    return Err(error);
                }
            };

            let source_name = if chart.source_music.is_empty() {
                format!("{}.ogg", chart.id)
            } else {
                chart.source_music.clone()
            };
            let staged_source = stage_root.join(SONGS_DIR_REL).join(&source_name);
            let repo_source = repo_root.join(SONGS_DIR_REL).join(&source_name);
            let source_audio = if staged_source.is_file() {
                staged_source
            } else if repo_source.is_file() {
                repo_source
            } else {
                let error = format!("找不到曲目原曲音频：{}", repo_source.display());
                emit(BuildEvent::Failed {
                    stage: BuildStage::BuildAudioAndPublish,
                    error: error.clone(),
                });
                return Err(error);
            };

            let dest = stage_rp.join(audio::SOUND_DIR_REL).join(&chart.id);
            let base_pct = 68.0 + (chart_idx as f32 / total_targets as f32) * 24.0;
            let span_pct = 24.0 / total_targets as f32;
            let chart_id_label = chart.id.clone();
            let beat_sound = request.baked_beat_sound(chart);
            if let Some(sound) = beat_sound {
                emit(BuildEvent::Log {
                    kind: LogKind::Info,
                    text: format!(
                        "[audio] 将{}打拍声混入 {chart_id_label} 的开局和检查点音轨",
                        sound.label()
                    ),
                });
            }
            let count = match audio::build_resume_audio_for_chart(
                &source_audio,
                &count_audio_path,
                chart,
                &dest,
                beat_sound,
                |step, clip_idx, clip_total| {
                    let p = base_pct + (clip_idx.saturating_sub(1) as f32 / clip_total.max(1) as f32) * span_pct;
                    emit(BuildEvent::StageProgress {
                        stage: BuildStage::BuildAudioAndPublish,
                        detail: format!(
                            "Vorbis 编码 {chart_id_label}/{step}.ogg ({clip_idx}/{clip_total})"
                        ),
                        progress: p,
                    });
                },
            ) {
                Ok(n) => n,
                Err(error) => {
                    emit(BuildEvent::Failed {
                        stage: BuildStage::BuildAudioAndPublish,
                        error: error.clone(),
                    });
                    return Err(error);
                }
            };
            encoded_clips += count;
            emit(BuildEvent::Log {
                kind: LogKind::Ok,
                text: format!(
                    "[audio] 已编码 {}/{} ({count} 条 96 kbps OGG)",
                    audio::SOUND_DIR_REL,
                    chart.id
                ),
            });
            generated_defs.extend(defs);
        } else {
            for sound in sounds {
                if !base_defs.contains_key(sound) {
                    let error = format!("{path}: unregistered sound {sound}");
                    emit(BuildEvent::Failed {
                        stage: BuildStage::BuildAudioAndPublish,
                        error: error.clone(),
                    });
                    return Err(error);
                }
            }
        }
    }

    emit(BuildEvent::Metric {
        key: BuildMetricKey::AudioClips,
        value: format!("{encoded_clips} 编"),
    });

    let mut final_sound_defs = if request.rebuild_all_audio {
        base_defs
    } else {
        let current_prefix = format!("{CHART_SOUND_PREFIX}{}.", request.song_id);
        let mut preserved = Map::new();
        for (k, v) in &registered_map {
            if !k.starts_with(&current_prefix) {
                preserved.insert(k.clone(), v.clone());
            }
        }
        preserved
    };
    for (k, v) in generated_defs {
        final_sound_defs.insert(k, v);
    }
    if final_sound_defs != registered_map {
        definitions_root.insert("sound_definitions".into(), Value::Object(final_sound_defs.clone()));
        let serialized = audio::serialize_sound_definitions(&definitions_root).map_err(|error| {
            emit(BuildEvent::Failed {
                stage: BuildStage::BuildAudioAndPublish,
                error: error.clone(),
            });
            error
        })?;
        let staged_defs = stage_rp.join(audio::DEFINITIONS_REL);
        if let Some(parent) = staged_defs.parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(&staged_defs, serialized).map_err(|e| {
            let error = format!("写入暂存 sound_definitions.json 失败：{e}");
            emit(BuildEvent::Failed {
                stage: BuildStage::BuildAudioAndPublish,
                error: error.clone(),
            });
            error
        })?;
    }

    // 全部暂存产物验证与编码完毕后，原子替换写入仓库目标路径。
    emit(BuildEvent::StageProgress {
        stage: BuildStage::BuildAudioAndPublish,
        detail: "正在将全部构建产物原子发布至行为包与资源包…".into(),
        progress: 94.0,
    });
    let mut staged_files = Vec::new();
    collect_files_recursive(stage_root, stage_root, &mut staged_files).map_err(|error| {
        emit(BuildEvent::Failed {
            stage: BuildStage::BuildAudioAndPublish,
            error: error.clone(),
        });
        error
    })?;
    staged_files.sort();
    let mut artifacts = Vec::with_capacity(staged_files.len());
    for rel in &staged_files {
        let src = stage_root.join(rel);
        let dst = repo_root.join(rel);
        artifacts.push(diff::inspect_staged_artifact(rel, &dst, &src));
    }
    for rel in &staged_files {
        let src = stage_root.join(rel);
        let dst = repo_root.join(rel);
        replace_file(&src, &dst).map_err(|error| {
            emit(BuildEvent::Failed {
                stage: BuildStage::BuildAudioAndPublish,
                error: error.clone(),
            });
            error
        })?;
    }

    // 清理已从 worlds.py 或检查点移除的过期恢复音轨。
    let mut removed_clips = 0usize;
    for obsolete_rel in obsolete_clip_paths(repo_root, &registered_map, &final_sound_defs) {
        let obsolete = repo_root.join(&obsolete_rel);
        let removed = diff::inspect_removed_artifact(&obsolete_rel, &obsolete);
        if fs::remove_file(&obsolete).is_ok() {
            removed_clips += 1;
            artifacts.push(removed);
        }
    }
    diff::sort_artifacts(&mut artifacts);

    // 如果当前以发布版独立目录运行，同步内置 resources/ 缓存。
    let _ = crate::resources::sync_bundled_resources_on_startup();

    emit(BuildEvent::Log {
        kind: LogKind::Ok,
        text: format!(
            "[publish] 已实装 {} 个文件（新编码 {encoded_clips} 条音轨，复用 {reused_clips} 条，清理 {removed_clips} 条过期音轨）",
            staged_files.len()
        ),
    });
    emit(BuildEvent::StageDone {
        stage: BuildStage::BuildAudioAndPublish,
        elapsed: t6.elapsed(),
        summary: format!("实装 {} 文件", staged_files.len()),
    });

    let summary = BuildSummary {
        total_elapsed: build_start.elapsed(),
        total_charts: charts.len(),
        total_glyphs: font_info.total_glyphs,
        added_glyphs: font_info.added_glyphs,
        atlas_dimensions: (tracks_info.atlas_width, tracks_info.atlas_height),
        encoded_clips,
        reused_clips,
        removed_clips,
        written_files: staged_files.len(),
        artifacts,
    };
    emit(BuildEvent::Finished(summary.clone()));
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path};

    use image::{Rgba, RgbaImage};
    use serde_json::json;
    use tempfile::tempdir;

    use super::{BuildEvent, BuildRequest, inspect_repo_for_project, preview_build, run_build};
    use crate::project::{EmbeddedAudio, EmbeddedCover};

    fn repo_root() -> &'static Path {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("editor parent is repo")
    }

    fn copy_file(src: &Path, dst: &Path) {
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::copy(src, dst).unwrap();
    }

    fn make_test_wav(sample_rate: u32, seconds: u32) -> Vec<u8> {
        let num_samples = sample_rate * seconds;
        let data_bytes = num_samples * 2;
        let mut buf = Vec::with_capacity(44 + data_bytes as usize);
        buf.extend_from_slice(b"RIFF");
        buf.extend_from_slice(&(36 + data_bytes).to_le_bytes());
        buf.extend_from_slice(b"WAVEfmt ");
        buf.extend_from_slice(&16u32.to_le_bytes());
        buf.extend_from_slice(&1u16.to_le_bytes());
        buf.extend_from_slice(&1u16.to_le_bytes());
        buf.extend_from_slice(&sample_rate.to_le_bytes());
        buf.extend_from_slice(&(sample_rate * 2).to_le_bytes());
        buf.extend_from_slice(&2u16.to_le_bytes());
        buf.extend_from_slice(&16u16.to_le_bytes());
        buf.extend_from_slice(b"data");
        buf.extend_from_slice(&data_bytes.to_le_bytes());
        for i in 0..num_samples {
            let t = i as f32 / sample_rate as f32;
            let s = ((t * 440.0 * std::f32::consts::TAU).sin() * 0.25 * 32767.0) as i16;
            buf.extend_from_slice(&s.to_le_bytes());
        }
        buf
    }

    #[test]
    fn full_pipeline_installs_project_into_isolated_repo() {
        let src_repo = repo_root();
        let tmp = tempdir().unwrap();
        let fake_repo = tmp.path();

        // 构建一个最小隔离仓库：故意不放入 test_chart3 的封面与音频文件，验证不会对其他项目做全量校验。
        for rel in [
            "assets/font/TerrarumSansBitmap.otf",
            "assets/sounds/count.ogg",
            "src/bp/adrb_scripts/common/config.py",
            "src/bp/adrb_scripts/lib/charts/test_chart3.py",
            "src/bp/adrb_scripts/modules/particle/ui/texts.py",
            "src/bp/adrb_scripts/modules/particle/ui/font_layout.py",
            "src/rp/textures/entity/adrb/font_atlas.png",
            "src/rp/particles/adrb/song_select.particle.json",
            "src/rp/sounds/sound_definitions.json",
            "src/rp/shaders/glsl/adrb_screen.fragment",
        ] {
            copy_file(&src_repo.join(rel), &fake_repo.join(rel));
        }

        // 写精简 worlds.py，仅包含 1 首已登记曲目
        let worlds_py = r##"# -*- coding: utf-8 -*-
START_MAP_LAYOUT = (
    "  ooooo",
    "> ooooo",
    "ooooxoo",
    "# ooooo  w w",
    "  ooooooooooooo",
    "    <",
)
WORLDS = (
    {
        'id': "copper_circuit",
        'name': "铜线回路",
        'charts': (
            ("3-X THE WIND-UP", "adrb_scripts.lib.charts.test_chart3"),
        ),
    },
    {
        'id': "classical",
        'name': "古典",
        'charts': (),
    },
)
"##;
        fs::write(
            fake_repo.join("src/bp/adrb_scripts/common/worlds.py"),
            worlds_py,
        )
        .unwrap();

        // 准备 6 秒 PCM WAV 音频测试非 OGG 转码分支
        let wav_bytes = make_test_wav(44_100, 6);
        let embedded = EmbeddedAudio::from_bytes("demo_build.wav".into(), wav_bytes);
        let cover_file = tmp.path().join("cover_src.png");
        RgbaImage::from_pixel(16, 16, Rgba([255, 100, 80, 255]))
            .save(&cover_file)
            .unwrap();

        let embedded_cover = EmbeddedCover::from_file(&cover_file).unwrap();
        let request = BuildRequest {
            repo_root: fake_repo.to_path_buf(),
            song_id: "demo_build".into(),
            display_name: "Demo Build构".into(),
            world_id: "classical".into(),
            chart_source: json!({
                "angle_data": [0.0, 0.0, 90.0, 90.0, 180.0, 180.0],
                "settings": { "bpm": 120.0, "song_filename": "demo_build.wav", "tile_shape": "Long" },
                "actions": [
                    { "floor": 2, "event_type": "Twirl" },
                    { "floor": 3, "event_type": "Checkpoint", "tile_offset": 0 }
                ]
            }),
            artist: "Test Artist".into(),
            beat_sound: crate::audio::BeatSound::HiHat,
            embedded_audio: Some(embedded),
            embedded_cover: Some(embedded_cover),
            cover_source: None,
            custom_shader: Some(
                "vec3 drawBackground_demo_bg(vec2 uv, highp vec2 world, highp float songTime) {\n    return vec3(uv, fract(songTime));\n}\n"
                    .into(),
            ),
            include_shader: true,
            shader_bg_name: "demo_bg".into(),
            rebuild_all_audio: false,
        };

        // 先执行无副作用预演，断言返回完整产物且仓库目录保持未写入。
        let preview_artifacts = preview_build(request.clone()).unwrap();
        assert!(!fake_repo.join("src/bp/adrb_scripts/lib/charts/demo_build.py").exists());
        assert!(!fake_repo.join("assets/songs/demo_build.ogg").exists());
        assert!(preview_artifacts.iter().any(|a| {
            a.path == "src/bp/adrb_scripts/lib/charts/demo_build.py"
                && a.status == super::ArtifactStatus::Added
        }));
        assert!(preview_artifacts.iter().any(|a| {
            a.path == "src/bp/adrb_scripts/common/worlds.py"
                && a.status == super::ArtifactStatus::Modified
        }));
        assert!(preview_artifacts.iter().any(|a| {
            a.path == "assets/songs/demo_build.ogg"
                && matches!(
                    a.detail,
                    super::ArtifactDetail::Binary {
                        planned_note: Some(_),
                        ..
                    }
                )
        }));
        assert!(preview_artifacts.iter().any(|a| {
            a.path == "src/rp/sounds/adrb/demo_build/0.ogg"
                && matches!(
                    &a.detail,
                    super::ArtifactDetail::Binary {
                        planned_note: Some(note),
                        ..
                    } if note.contains("高帽镲打拍声")
                )
        }));
        assert!(
            preview_artifacts
                .iter()
                .any(|a| a.path == "src/rp/textures/entity/adrb/track_data.png")
        );

        let mut stages_done = 0usize;
        let summary = run_build(request, |ev| {
            if matches!(ev, BuildEvent::StageDone { .. }) {
                stages_done += 1;
            }
        })
        .unwrap();

        assert_eq!(stages_done, 6);
        assert_eq!(summary.total_charts, 2);
        assert!(summary.added_glyphs >= 1);
        assert_eq!(summary.encoded_clips, 2); // demo_build (0 & 3)
        assert_eq!(summary.reused_clips, 0);

        assert!(fake_repo.join("assets/songs/demo_build.ogg").is_file());
        assert!(
            fake_repo
                .join("src/bp/adrb_scripts/lib/charts/demo_build.py")
                .is_file()
        );
        assert!(
            fake_repo
                .join("src/rp/textures/particle/adrb/song_cover/demo_build.png")
                .is_file()
        );
        let demo_particle_path =
            fake_repo.join("src/rp/particles/adrb/song_cover/demo_build.particle.json");
        assert!(demo_particle_path.is_file());
        let demo_particle = fs::read_to_string(&demo_particle_path).unwrap();
        assert!(demo_particle.contains("textures/particle/adrb/song_cover/demo_build"));
        assert!(
            !fake_repo
                .join("src/rp/particles/adrb/song_cover/test_chart3.particle.json")
                .exists()
        );
        let sound_defs =
            fs::read_to_string(fake_repo.join("src/rp/sounds/sound_definitions.json")).unwrap();
        assert!(sound_defs.contains("adrb.chart.test_chart3.0"));
        assert!(sound_defs.contains("adrb.chart.demo_build.0"));
        assert!(
            fake_repo
                .join("src/rp/shaders/glsl/adrb_bg_demo_bg.h")
                .is_file()
        );
        assert!(
            fake_repo
                .join("src/rp/shaders/glsl/adrb_backgrounds.h")
                .is_file()
        );
        assert!(
            fake_repo
                .join("src/rp/textures/entity/adrb/track_data.png")
                .is_file()
        );
        assert!(
            fake_repo
                .join("src/rp/sounds/adrb/demo_build/0.ogg")
                .is_file()
        );
        assert!(
            fake_repo
                .join("src/rp/sounds/adrb/demo_build/3.ogg")
                .is_file()
        );

        let ctx = inspect_repo_for_project(fake_repo).unwrap();
        assert_eq!(ctx.total_registered_charts, 2);
        assert_eq!(
            ctx.existing_backgrounds.get("adrb_scripts.lib.charts.demo_build"),
            Some(&("demo_bg".to_owned(), 6.0))
        );
        let demo_py =
            fs::read_to_string(fake_repo.join("src/bp/adrb_scripts/lib/charts/demo_build.py"))
                .unwrap();
        assert!(demo_py.contains("'background': (\"demo_bg\", 6.0),"));

        let demo_art = summary
            .artifacts
            .iter()
            .find(|a| a.path == "src/bp/adrb_scripts/lib/charts/demo_build.py")
            .expect("demo_build.py artifact");
        assert_eq!(demo_art.status, super::ArtifactStatus::Added);
        assert!(matches!(demo_art.detail, super::ArtifactDetail::TextDiff { .. }));

        let worlds_art = summary
            .artifacts
            .iter()
            .find(|a| a.path == "src/bp/adrb_scripts/common/worlds.py")
            .expect("worlds.py artifact");
        assert_eq!(worlds_art.status, super::ArtifactStatus::Modified);
        match &worlds_art.detail {
            super::ArtifactDetail::TextDiff { lines, .. } => {
                assert!(lines.iter().any(|l| {
                    l.kind == super::DiffLineKind::Added && l.text.contains("demo_build")
                }));
            }
            other => panic!("unexpected worlds.py detail: {other:?}"),
        }

        let track_art = summary
            .artifacts
            .iter()
            .find(|a| a.path == "src/rp/textures/entity/adrb/track_data.png")
            .expect("track_data.png artifact");
        assert!(matches!(track_art.detail, super::ArtifactDetail::Binary { .. }));

        for rel in [
            "src/bp/adrb_scripts/lib/charts/demo_build.py",
            "src/bp/adrb_scripts/common/worlds.py",
            "src/bp/adrb_scripts/modules/particle/ui/font_layout.py",
            "src/rp/shaders/glsl/adrb_font_layout.h",
            "src/rp/shaders/glsl/adrb_track_layout.h",
            "src/rp/shaders/glsl/adrb_bg_demo_bg.h",
            "src/rp/shaders/glsl/adrb_backgrounds.h",
            "src/rp/particles/adrb/song_cover/demo_build.particle.json",
            "src/rp/sounds/sound_definitions.json",
        ] {
            let content = fs::read_to_string(fake_repo.join(rel)).unwrap();
            assert!(content.contains("\r\n"), "{rel} 应使用 CRLF 换行符");
            assert!(
                !content.replace("\r\n", "").contains('\n'),
                "{rel} 不应包含裸 LF 换行符"
            );
        }
    }
}
