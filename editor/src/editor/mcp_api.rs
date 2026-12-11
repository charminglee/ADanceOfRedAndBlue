use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{App, Context, Window};
use serde_json::{Value, json};

use super::{
    Editor, LoadedProject, ShaderCompileStatus, ViewportMode, ensure_project_extension,
    load_external_song, load_tracks_for_audio, state,
};
use crate::{
    audio::Track,
    chart::{self, Chart, ChartGeometry},
    mcp::McpState,
    preview::Preview,
    project::{AdrbProject, EmbeddedAudio, EmbeddedCover, ProjectMetadata},
};

pub(crate) struct ProjectSaveSnapshot {
    pub path: Option<PathBuf>,
    pub project: AdrbProject,
}

impl Editor {
    pub(crate) fn mcp_set_state(&mut self, state: McpState, cx: &mut Context<Self>) {
        self.mcp_state = state;
        cx.notify();
    }

    pub(crate) fn mcp_has_session(&self, session_id: &str) -> bool {
        self.mcp_state.has_session(session_id)
    }

    pub(crate) fn mcp_agent_connected(
        &mut self,
        session_id: String,
        name: String,
        version: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.mcp_state.record_connected(session_id, name, version);
        cx.notify();
    }

    pub(crate) fn mcp_agent_activity(
        &mut self,
        session_id: &str,
        tool: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.mcp_state.record_activity(session_id, tool);
        cx.notify();
    }

    pub(crate) fn mcp_agent_disconnected(&mut self, session_id: &str, cx: &mut Context<Self>) {
        if self.mcp_state.record_disconnected(session_id) {
            cx.notify();
        }
    }

    pub(crate) fn mcp_status_json(&self) -> Value {
        match &self.mcp_state {
            McpState::Starting => json!({ "status": "starting", "agents": [] }),
            McpState::Listening {
                port,
                endpoint,
                agents,
            } => {
                let agent_list: Vec<Value> = agents
                    .iter()
                    .map(|agent| {
                        json!({
                            "session_id": agent.session_id,
                            "name": agent.name,
                            "version": agent.version,
                            "last_tool": agent.last_tool,
                        })
                    })
                    .collect();
                json!({
                    "status": if agents.is_empty() { "listening" } else { "connected" },
                    "port": port,
                    "endpoint": endpoint,
                    "agents": agent_list,
                })
            }
            McpState::Error(error) => json!({
                "status": "error",
                "error": error,
                "agents": [],
            }),
        }
    }

    pub(crate) fn mcp_renderer(&self) -> Preview {
        self.preview.renderer.clone()
    }

    pub(crate) fn mcp_has_chart(&self) -> bool {
        self.chart.is_some()
    }

    pub(crate) fn mcp_chart(&self) -> Option<&Chart> {
        self.chart.as_ref()
    }

    pub(crate) fn mcp_tracks(&self) -> Arc<[Track]> {
        Arc::clone(&self.tracks)
    }

    pub(crate) fn mcp_project_audio(&self) -> Option<EmbeddedAudio> {
        self.project_audio.clone()
    }

    pub(crate) fn mcp_shader_state(&self, cx: &App) -> Value {
        let source = self.shader_editor.read(cx).text().to_owned();
        let (status, entry, error) = match &self.shader_status {
            ShaderCompileStatus::Default => ("default", None, None),
            ShaderCompileStatus::Compiling => ("compiling", None, None),
            ShaderCompileStatus::Applied(name) => ("applied", Some(name.as_str()), None),
            ShaderCompileStatus::Error(err) => ("error", None, Some(err.as_ref())),
        };
        json!({
            "has_custom_shader": !source.trim().is_empty(),
            "status": status,
            "entry": entry,
            "error": error,
            "source": source,
        })
    }

    pub(crate) fn mcp_summary(&self, cx: &App) -> Value {
        let mcp = self.mcp_status_json();
        let Some(chart) = &self.chart else {
            return json!({
                "loaded": false,
                "mcp": mcp,
                "message": "当前尚未打开任何谱面工程"
            });
        };
        let actions_count = chart
            .source
            .get("actions")
            .and_then(Value::as_array)
            .map_or(0, Vec::len);
        let sections: Vec<Value> = chart
            .sections
            .iter()
            .map(|(floor, name)| json!({ "floor": floor, "name": name }))
            .collect();
        let tracks: Vec<Value> = self
            .tracks
            .iter()
            .enumerate()
            .map(|(index, track)| {
                json!({
                    "name": track.name,
                    "path": track.path.to_string_lossy(),
                    "duration": (track.duration * 10000.0).round() / 10000.0,
                    "muted": self.is_track_muted(index),
                })
            })
            .collect();
        let shader = self.mcp_shader_state(cx);
        let viewport = match self.viewport_mode {
            ViewportMode::Chart => "chart",
            ViewportMode::ChartData => "chart_data",
            ViewportMode::Shader => "shader",
        };
        json!({
            "loaded": true,
            "mcp": mcp,
            "path": chart.path.as_ref().map(|p| p.to_string_lossy().into_owned()),
            "dirty": self.dirty,
            "can_undo": self.history.can_undo(),
            "can_redo": self.history.can_redo(),
            "title": chart.title,
            "metadata": &self.project_meta,
            "tile_count": chart.steps.len(),
            "angle_count": chart.source.get("angle_data").and_then(Value::as_array).map_or(0, Vec::len),
            "action_count": actions_count,
            "duration": (self.duration() * 10000.0).round() / 10000.0,
            "chart_duration": (chart.duration * 10000.0).round() / 10000.0,
            "sections": sections,
            "tracks": tracks,
            "shader": {
                "has_custom_shader": shader["has_custom_shader"],
                "status": shader["status"],
                "entry": shader["entry"],
                "error": shader["error"],
            },
            "view": {
                "selected_floor": self.selected,
                "time": (self.time * 10000.0).round() / 10000.0,
                "playing": self.playing,
                "speed": self.speed,
                "viewport": viewport,
                "preview_camera": self.preview_camera,
                "show_tile_numbers": self.show_tile_numbers,
            }
        })
    }

    pub(crate) fn mcp_install_loaded_project(
        &mut self,
        loaded: LoadedProject,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let auto_separate = loaded.auto_separate.clone();
        self.use_project(loaded, window, cx);
        if let Some(song) = auto_separate {
            self.start_auto_separate(song, cx);
        }
        cx.notify();
    }

    pub(crate) fn mcp_commit_chart_edit(
        &mut self,
        source: Value,
        geometry: ChartGeometry,
        record_history: bool,
        jump_floor: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let path = self
            .chart
            .as_ref()
            .ok_or("当前尚未打开任何谱面工程")?
            .path
            .clone();
        let previous_selected = self.selected;
        let mut chart = Chart::from_source(source, path, geometry);
        chart.title = self.project_meta.display_title(&chart.title).to_owned();
        if record_history && let Some(previous) = &self.chart {
            self.history.record(&previous.source, previous_selected);
        }
        self.chart = Some(chart);
        self.sync_chart_data_editor(false, cx);
        let duration = self.duration();
        self.wave_view.clamp(duration);
        if let Some(chart) = &self.chart {
            if let Some(target) = jump_floor {
                self.selected = target.min(chart.steps.len());
                self.camera.center = chart.tile_location(self.selected).0;
            } else {
                self.selected = self.selected.min(chart.steps.len());
            }
            self.selected_floors
                .retain(|&floor| floor <= chart.steps.len());
            self.time = self.time.min(duration);
        }
        self.sync_dirty();
        self.saved = None;
        self.clear_message();
        self.replace_preview_chart(Some(window), cx);
        self.sync_tile_inspector(cx);
        cx.notify();
        Ok(())
    }

    pub(crate) fn mcp_peek_undo_redo(&self, redo: bool) -> Option<Value> {
        if redo {
            self.history.peek_redo()
        } else {
            self.history.peek_undo()
        }
    }

    pub(crate) fn mcp_commit_undo_redo(
        &mut self,
        redo: bool,
        source: Value,
        geometry: ChartGeometry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let path = self
            .chart
            .as_ref()
            .ok_or("当前尚未打开任何谱面工程")?
            .path
            .clone();
        let previous_selected = self.selected;
        let mut chart = Chart::from_source(source, path, geometry);
        chart.title = self.project_meta.display_title(&chart.title).to_owned();
        let restored = if let Some(previous) = &self.chart {
            if redo {
                self.history.commit_redo(&previous.source, previous_selected)
            } else {
                self.history.commit_undo(&previous.source, previous_selected)
            }
        } else {
            None
        };
        self.chart = Some(chart);
        self.sync_chart_data_editor(false, cx);
        let duration = self.duration();
        self.wave_view.clamp(duration);
        if let Some(chart) = &self.chart {
            let target = restored.unwrap_or(self.selected).min(chart.steps.len());
            self.selected = target;
            self.selected_floors
                .retain(|&floor| floor <= chart.steps.len());
            self.time = self.time.min(duration);
            if !self.playing {
                self.camera.center = chart.tile_location(target).0;
            }
        }
        self.sync_dirty();
        self.saved = None;
        self.clear_message();
        self.replace_preview_chart(Some(window), cx);
        self.sync_tile_inspector(cx);
        cx.notify();
        Ok(())
    }

    pub(crate) fn mcp_update_metadata(
        &mut self,
        title: Option<String>,
        artist: Option<String>,
        charter: Option<String>,
        difficulty: Option<String>,
        world: Option<String>,
        description: Option<String>,
        tags: Option<Vec<String>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Value, String> {
        if self.chart.is_none() {
            return Err("当前尚未打开任何谱面工程".into());
        }
        if let Some(v) = title {
            self.project_meta.title = v.trim().to_owned();
        }
        if let Some(v) = artist {
            self.project_meta.artist = v.trim().to_owned();
        }
        if let Some(v) = charter {
            self.project_meta.charter = v.trim().to_owned();
        }
        if let Some(v) = difficulty {
            self.project_meta.difficulty = v.trim().to_owned();
        }
        if let Some(v) = world {
            self.project_meta.world = v.trim().to_owned();
        }
        if let Some(v) = description {
            self.project_meta.description = v.trim().to_owned();
        }
        if let Some(v) = tags {
            self.project_meta.tags = v
                .into_iter()
                .map(|t| t.trim().to_owned())
                .filter(|t| !t.is_empty())
                .collect();
        }
        self.project_meta.touch();
        if let Some(chart) = &mut self.chart {
            if let Some(settings) = chart
                .source
                .get_mut("settings")
                .and_then(Value::as_object_mut)
            {
                if self.project_meta.artist.is_empty() {
                    settings.remove("artist");
                } else {
                    settings.insert(
                        "artist".into(),
                        Value::String(self.project_meta.artist.clone()),
                    );
                }
            }
            let fallback = chart
                .path
                .as_deref()
                .and_then(Path::file_stem)
                .and_then(|s| s.to_str())
                .unwrap_or("未命名谱面");
            chart.title = self.project_meta.display_title(fallback).to_owned();
        }
        self.sync_chart_data_editor(false, cx);
        self.project_dirty = true;
        self.sync_dirty();
        self.saved = None;
        window.set_window_title(&self.window_title());
        cx.notify();
        serde_json::to_value(&self.project_meta).map_err(|e| e.to_string())
    }

    pub(crate) fn mcp_snapshot_for_save(
        &self,
        explicit_path: Option<PathBuf>,
        cx: &App,
    ) -> Result<ProjectSaveSnapshot, String> {
        let chart = self.chart.as_ref().ok_or("当前尚未打开任何谱面工程")?;
        let target = match explicit_path {
            Some(path) => Some(ensure_project_extension(path)),
            None => chart
                .path
                .clone()
                .filter(|path| chart::is_adrb_project(path)),
        };
        let shader_text = self.shader_editor.read(cx).text().to_owned();
        let shader = (!shader_text.trim().is_empty()).then_some(shader_text);
        Ok(ProjectSaveSnapshot {
            path: target,
            project: AdrbProject {
                metadata: self.project_meta.clone(),
                chart: chart.source.clone(),
                audio: self.project_audio.clone(),
                cover: self.project_cover.clone(),
                shader,
            },
        })
    }

    pub(crate) fn mcp_mark_saved(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.project_meta.touch();
        if let Some(chart) = &mut self.chart {
            let fallback = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("未命名谱面");
            chart.title = self.project_meta.display_title(fallback).to_owned();
            self.recent_charts = state::save_last_chart(&path);
            self.suggested_save_dir = path.parent().map(Path::to_path_buf);
            self.suggested_save_stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .map(str::to_owned);
            chart.path = Some(path);
        }
        window.set_window_title(&self.window_title());
        self.history.mark_saved();
        self.project_dirty = false;
        self.sync_dirty();
        self.clear_message();
        cx.notify();
    }

    pub(crate) fn mcp_apply_audio(
        &mut self,
        embedded: Option<EmbeddedAudio>,
        tracks: Vec<Track>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.chart.is_none() {
            return Err("当前尚未打开任何谱面工程".into());
        }
        self.pause();
        let filename = embedded
            .as_ref()
            .map(|a| a.meta.filename.clone())
            .unwrap_or_default();
        self.project_meta.audio = embedded.as_ref().map(|a| a.meta.clone());
        self.project_meta.touch();
        self.project_audio = embedded;
        if let Some(chart) = &mut self.chart
            && let Some(settings) = chart
                .source
                .get_mut("settings")
                .and_then(Value::as_object_mut)
        {
            settings.insert("song_filename".into(), Value::String(filename));
        }
        self.sync_chart_data_editor(false, cx);
        self.tracks = tracks.into();
        self.muted_tracks = vec![false; self.tracks.len()];
        self.track_generation += 1;
        self.separating_generation = None;
        self.audio_progress = None;
        let duration = self.duration();
        self.time = self.time.min(duration);
        self.wave_view.reset(duration);
        self.project_dirty = true;
        self.sync_dirty();
        self.saved = None;
        self.clear_message();
        cx.notify();
        Ok(())
    }

    pub(crate) fn mcp_apply_cover(
        &mut self,
        embedded: Option<EmbeddedCover>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        if self.chart.is_none() {
            return Err("当前尚未打开任何谱面工程".into());
        }
        self.project_meta.cover = embedded.as_ref().map(|c| c.meta.clone());
        self.project_meta.touch();
        self.project_cover = embedded;
        self.project_dirty = true;
        self.sync_dirty();
        self.saved = None;
        self.clear_message();
        cx.notify();
        Ok(())
    }

    pub(crate) fn mcp_apply_stems(&mut self, tracks: Vec<Track>, cx: &mut Context<Self>) {
        let all_muted = self.all_tracks_muted();
        self.tracks = tracks.into();
        self.muted_tracks = vec![all_muted; self.tracks.len()];
        self.track_generation += 1;
        self.separating_generation = None;
        self.audio_progress = None;
        let duration = self.duration();
        self.time = self.time.min(duration);
        self.wave_view.clamp(duration);
        if self.playing {
            self.sync_audio();
        }
        cx.notify();
    }

    pub(crate) fn mcp_apply_shader_result(
        &mut self,
        source: String,
        result: Result<Option<String>, String>,
        cx: &mut Context<Self>,
    ) {
        self.shader_compile_seq += 1;
        self.shader_compile_pending = false;
        self.shader_editor
            .update(cx, |se, cx| se.reset_text(source, cx));
        let line_count = self.shader_editor.read(cx).line_count();
        match result {
            Ok(Some(entry)) => {
                self.shader_status = ShaderCompileStatus::Applied(entry);
                self.shader_editor
                    .update(cx, |se, cx| se.set_error_line(None, cx));
                self.preview.bump_shader_revision();
            }
            Ok(None) => {
                self.shader_status = ShaderCompileStatus::Default;
                self.shader_editor
                    .update(cx, |se, cx| se.set_error_line(None, cx));
                self.preview.bump_shader_revision();
            }
            Err(error) => {
                let line = crate::preview::extract_error_line(&error, line_count);
                self.shader_editor
                    .update(cx, |se, cx| se.set_error_line(line, cx));
                self.shader_status = ShaderCompileStatus::Error(error.into());
            }
        }
        if self.chart.is_some() {
            self.project_dirty = true;
            self.sync_dirty();
            self.saved = None;
        }
        cx.notify();
    }

    pub(crate) fn mcp_control_view(
        &mut self,
        floor: Option<usize>,
        time: Option<f64>,
        playing: Option<bool>,
        speed: Option<u8>,
        viewport: Option<&str>,
        preview_camera: Option<bool>,
        show_tile_numbers: Option<bool>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Value, String> {
        if let Some(vp) = viewport {
            let mode = match vp {
                "chart" => ViewportMode::Chart,
                "chart_data" => ViewportMode::ChartData,
                "shader" => ViewportMode::Shader,
                other => return Err(format!("不支持的 viewport 模式：{other}")),
            };
            self.set_viewport_mode(mode, window, cx);
        }
        if let Some(flag) = preview_camera {
            if flag {
                self.preview_camera = true;
                self.show_wheel = false;
            } else {
                self.sync_free_camera();
            }
        }
        if let Some(flag) = show_tile_numbers {
            self.show_tile_numbers = flag;
        }
        if let Some(spd) = speed {
            self.speed = spd.min(100);
        }
        if let Some(target_floor) = floor {
            self.jump(target_floor, cx);
        } else if let Some(target_time) = time {
            self.show_wheel = false;
            self.seek(target_time);
            let duration = self.duration();
            self.wave_view.ensure_visible(self.time, duration, 0.5);
            self.sync_audio();
        }
        if let Some(want_play) = playing {
            if want_play && !self.playing {
                self.toggle_play(cx);
            } else if !want_play && self.playing {
                self.pause();
            }
        } else if speed.is_some() && self.playing {
            self.sync_audio();
        }
        cx.notify();
        Ok(self.mcp_summary(cx)["view"].clone())
    }
}

pub(crate) fn build_loaded_project_for_audio(
    chart: Chart,
    metadata: ProjectMetadata,
    audio: Option<EmbeddedAudio>,
    cover: Option<EmbeddedCover>,
    shader: Option<String>,
    shader_result: Result<Option<String>, String>,
    saved: bool,
    suggested_dir: Option<PathBuf>,
    suggested_stem: Option<String>,
    recent_path: Option<PathBuf>,
) -> LoadedProject {
    let (tracks, warning, auto_separate) = match &audio {
        Some(embedded) => match embedded.materialize_cached() {
            Ok(cached) => load_tracks_for_audio(cached),
            Err(error) => (
                Vec::new(),
                Some(format!("音频缓存失败 · {error}")),
                None,
            ),
        },
        None => (Vec::new(), None, None),
    };
    LoadedProject {
        chart,
        metadata,
        audio,
        cover,
        shader,
        shader_result,
        tracks,
        auto_separate,
        warning,
        saved,
        suggested_dir,
        suggested_stem,
        recent_path,
    }
}

pub(crate) fn build_loaded_project_for_external_song(
    chart: Chart,
    mut metadata: ProjectMetadata,
    song_candidate: Option<PathBuf>,
    shader_result: Result<Option<String>, String>,
    saved: bool,
    suggested_dir: Option<PathBuf>,
    suggested_stem: Option<String>,
    recent_path: Option<PathBuf>,
) -> LoadedProject {
    let (audio, tracks, warning, auto_separate) = load_external_song(song_candidate, &mut metadata);
    LoadedProject {
        chart,
        metadata,
        audio,
        cover: None,
        shader: None,
        shader_result,
        tracks,
        auto_separate,
        warning,
        saved,
        suggested_dir,
        suggested_stem,
        recent_path,
    }
}
