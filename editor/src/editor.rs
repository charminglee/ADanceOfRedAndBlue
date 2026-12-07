use std::{
    cell::Cell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui::{
    Bounds, Context, FocusHandle, KeyDownEvent, KeyUpEvent, MouseMoveEvent, MouseUpEvent,
    PathPromptOptions, Pixels, Point, PromptButton, PromptLevel, SharedString, Size, Window, px,
};
use serde_json::Value;

use crate::{
    audio::{Playback, Track},
    board::{self, Camera, DIRECTIONS},
    chart::{self, Chart},
    timeline::TimelineView,
};

mod board_preview;
mod history;
mod reload;
pub(crate) mod state;
#[cfg(target_os = "windows")]
mod titlebar;
mod view;

use board_preview::BoardPreview;
use history::History;

const TOP_HEIGHT: f32 = crate::theme::scaled(38.0);
const SLIDER_THUMB: f32 = crate::theme::scaled(11.0);

#[derive(Clone, Copy)]
enum Surface {
    Board,
    Speed,
    Position,
    Waves,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Split {
    Inspector,
    Timeline,
    Legend,
}

#[derive(Clone, Copy)]
struct PanelSizes {
    inspector: f32,
    timeline: f32,
    legend: f32,
}

impl Default for PanelSizes {
    fn default() -> Self {
        Self {
            inspector: crate::theme::scaled(264.0),
            timeline: crate::theme::scaled(228.0),
            legend: crate::theme::scaled(128.0),
        }
    }
}

impl PanelSizes {
    fn inspector_width(self, viewport_width: f32) -> f32 {
        let min = crate::theme::scaled(180.0);
        let max = (viewport_width - crate::theme::scaled(320.0))
            .min(crate::theme::scaled(520.0))
            .max(min);
        self.inspector.clamp(min, max)
    }

    fn timeline_height(self, viewport_height: f32) -> f32 {
        let min = crate::theme::scaled(120.0);
        let max = (viewport_height - TOP_HEIGHT - crate::theme::scaled(200.0))
            .min(viewport_height * 0.65)
            .max(min);
        self.timeline.clamp(min, max)
    }

    fn legend_width(self, viewport_width: f32) -> f32 {
        let min = crate::theme::scaled(96.0);
        let max = (viewport_width * 0.4)
            .min(crate::theme::scaled(320.0))
            .max(min);
        self.legend.clamp(min, max)
    }

    fn current(self, split: Split, viewport: Size<Pixels>) -> f32 {
        match split {
            Split::Inspector => self.inspector_width(f32::from(viewport.width)),
            Split::Timeline => self.timeline_height(f32::from(viewport.height)),
            Split::Legend => self.legend_width(f32::from(viewport.width)),
        }
    }

    fn resize(&mut self, split: Split, initial: f32, delta: Point<Pixels>, viewport: Size<Pixels>) {
        let width = f32::from(viewport.width);
        let height = f32::from(viewport.height);
        match split {
            Split::Inspector => {
                self.inspector = initial - f32::from(delta.x);
                self.inspector = self.inspector_width(width);
            }
            Split::Timeline => {
                self.timeline = initial - f32::from(delta.y);
                self.timeline = self.timeline_height(height);
            }
            Split::Legend => {
                self.legend = initial + f32::from(delta.x);
                self.legend = self.legend_width(width);
            }
        }
    }
}

enum Drag {
    Pan {
        origin: Point<Pixels>,
        last: Point<Pixels>,
        moved: bool,
    },
    Scrub(Surface),
    Resize {
        split: Split,
        origin: Point<Pixels>,
        initial: f32,
    },
}

enum FileAction {
    New,
    Open(Option<PathBuf>),
    Close,
    Rebuild,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Job {
    Confirm,
    Open,
    Edit,
    Save,
}

#[derive(Clone, Copy)]
enum EditTransition {
    Edit { jump: Option<usize> },
    Undo,
    Redo,
}

#[derive(Clone)]
struct AudioProgress {
    ratio: Option<f32>,
    stage: SharedString,
}

pub struct Editor {
    focus: FocusHandle,
    board_focus: FocusHandle,
    areas: [Rc<Cell<Bounds<Pixels>>>; 4],
    #[cfg(target_os = "windows")]
    titlebar: titlebar::NativeTitlebar,
    drag: Option<Drag>,
    panels: PanelSizes,
    wave_hover: Option<f32>,
    wave_view: TimelineView,
    camera: Camera,
    chart: Option<Chart>,
    preview: BoardPreview,
    selected: usize,
    show_wheel: bool,
    show_tile_numbers: bool,
    preview_camera: bool,
    history: History,
    tracks: Arc<[Track]>,
    muted_tracks: Vec<bool>,
    track_generation: u64,
    separating_generation: Option<u64>,
    audio_progress: Option<AudioProgress>,
    audio: Playback,
    time: f64,
    speed: u8,
    playing: bool,
    last_frame: Option<Instant>,
    playtest: bool,
    dirty: bool,
    job: Option<Job>,
    saved: Option<(bool, Instant)>,
    recent_charts: Vec<PathBuf>,
    recent_menu_open: bool,
    recent_anchor: Rc<Cell<Bounds<Pixels>>>,
    logo_hovered: bool,
    logo_hover_t: f32,
    logo_hover_at: Option<Instant>,
    reload: Option<reload::ReloadState>,
    message: Option<SharedString>,
}

impl Editor {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus);
        #[cfg(target_os = "windows")]
        let message = {
            let editor = cx.weak_entity();
            let context = window.to_async(cx);
            crate::windows_integration::install_file_drop(window, move |path| {
                let editor = editor.clone();
                context
                    .spawn(async move |cx| {
                        let _ = cx.update(|window, app| {
                            let _ =
                                editor.update(app, |editor, cx| editor.open_path(path, window, cx));
                        });
                    })
                    .detach();
            })
            .err()
            .map(|error| format!("注册文件拖放失败 · {error}").into())
        };
        #[cfg(not(target_os = "windows"))]
        let message = None;
        Self {
            focus,
            board_focus: cx.focus_handle().tab_stop(true),
            areas: std::array::from_fn(|_| Rc::new(Cell::new(Bounds::default()))),
            #[cfg(target_os = "windows")]
            titlebar: titlebar::NativeTitlebar::new(window),
            drag: None,
            panels: PanelSizes::default(),
            wave_hover: None,
            wave_view: TimelineView::default(),
            camera: Camera {
                center: [0.0, 0.0],
                scale: 66.0,
            },
            chart: None,
            preview: BoardPreview::new(cx),
            selected: 0,
            show_wheel: false,
            show_tile_numbers: false,
            preview_camera: true,
            history: History::new(),
            tracks: Arc::from([]),
            muted_tracks: Vec::new(),
            track_generation: 0,
            separating_generation: None,
            audio_progress: None,
            audio: Playback::new(),
            time: 0.0,
            speed: 100,
            playing: false,
            last_frame: None,
            playtest: false,
            dirty: false,
            job: None,
            saved: None,
            recent_charts: state::recent_charts(),
            recent_menu_open: false,
            recent_anchor: Rc::new(Cell::new(Bounds::default())),
            logo_hovered: false,
            logo_hover_t: 0.0,
            logo_hover_at: None,
            reload: None,
            message,
        }
    }

    pub fn confirm_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.job.is_some() {
            return false;
        }
        if !self.dirty {
            return true;
        }
        self.file_action(FileAction::Close, window, cx);
        false
    }

    pub fn open_path(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.file_action(FileAction::Open(Some(path)), window, cx);
    }

    pub(super) fn toggle_recent_menu(&mut self, cx: &mut Context<Self>) {
        if self.job.is_some() || self.is_reloading() {
            return;
        }
        self.recent_menu_open = !self.recent_menu_open;
        if self.recent_menu_open {
            self.recent_charts = state::recent_charts();
            self.show_wheel = false;
        }
        cx.notify();
    }

    pub(super) fn close_recent_menu(&mut self, cx: &mut Context<Self>) {
        if self.recent_menu_open {
            self.recent_menu_open = false;
            cx.notify();
        }
    }

    pub(super) fn select_recent_chart(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.recent_menu_open = false;
        let is_current = self
            .chart
            .as_ref()
            .and_then(|chart| chart.path.as_deref())
            .is_some_and(|current| state::same_path(current, &path));
        if is_current && !self.dirty {
            cx.notify();
            return;
        }
        self.open_path(path, window, cx);
    }

    fn file_action(&mut self, action: FileAction, window: &mut Window, cx: &mut Context<Self>) {
        if self.job.is_some() || self.is_reloading() {
            return;
        }
        self.recent_menu_open = false;
        if !self.dirty {
            self.perform_file_action(action, window, cx);
            return;
        }
        self.job = Some(Job::Confirm);
        let response = window.prompt(
            PromptLevel::Warning,
            "放弃未保存的更改？",
            Some("返回编辑器后可先保存当前谱面。"),
            &[
                PromptButton::Cancel("返回编辑器".into()),
                PromptButton::new("放弃更改"),
            ],
            cx,
        );
        let editor = cx.weak_entity();
        window
            .spawn(cx, async move |cx| {
                let discard = response.await == Ok(1);
                let _ = cx.update(|window, app| {
                    let _ = editor.update(app, |editor, cx| {
                        editor.job = None;
                        if discard {
                            editor.perform_file_action(action, window, cx);
                        }
                        cx.notify();
                    });
                });
            })
            .detach();
    }

    fn perform_file_action(
        &mut self,
        action: FileAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            FileAction::New => self.open(None, true, window, cx),
            FileAction::Open(path) => self.open(path, false, window, cx),
            FileAction::Close => window.remove_window(),
            FileAction::Rebuild => self.start_fullscreen_reload(cx),
        }
        cx.notify();
    }

    pub(super) fn window_title(&self) -> String {
        match &self.chart {
            Some(chart) => format!("ADRB Editor - {}", chart.title),
            None => "ADRB Editor".to_owned(),
        }
    }

    fn use_chart(
        &mut self,
        chart: Chart,
        tracks: Vec<Track>,
        saved: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.playing = false;
        self.audio.stop();
        self.time = 0.0;
        self.speed = 100;
        self.last_frame = None;
        self.playtest = false;
        self.selected = 0;
        self.show_wheel = !saved;
        self.preview_camera = saved;
        self.history.reset(saved);
        self.camera = Camera {
            center: chart.steps[0].center,
            scale: 66.0,
        };
        if let Some(path) = chart.path.as_deref() {
            self.recent_charts = state::save_last_chart(path);
        }
        self.chart = Some(chart);
        window.set_window_title(&self.window_title());
        self.replace_preview_chart(Some(window), cx);
        self.tracks = tracks.into();
        self.muted_tracks = vec![false; self.tracks.len()];
        let duration = self.duration();
        self.wave_view.reset(duration);
        self.track_generation += 1;
        self.separating_generation = None;
        self.audio_progress = None;
        self.dirty = self.history.is_dirty();
        self.saved = None;
        self.message = None;
    }

    fn open(
        &mut self,
        path: Option<PathBuf>,
        new: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.job = Some(Job::Open);
        self.show_wheel = false;
        self.pause();
        let picker = (!new && path.is_none())
            .then(|| cx.prompt_for_paths(picker_options("打开谱面（.adofai、.json、.txt、.py）")));
        let background = cx.background_executor().clone();
        let renderer = self.preview.renderer.clone();
        let editor = cx.weak_entity();
        window
            .spawn(cx, async move |cx| {
                let result = async {
                    let path = match picker {
                        Some(picker) => picked_paths(picker.await.ok())?
                            .and_then(|paths| paths.into_iter().next()),
                        None => path,
                    };
                    let source = if let Some(path) = path.clone() {
                        if chart::is_py_chart(&path) {
                            renderer.read_py(&path).await?
                        } else {
                            background
                                .spawn(async move { chart::read_document(&path) })
                                .await?
                        }
                    } else if new {
                        chart::blank_source()
                    } else {
                        return Ok(None);
                    };
                    let steps = renderer.compile(&source, path.as_deref()).await?;
                    let chart = Chart::from_source(source, path, steps);
                    let result = background
                        .spawn(async move {
                            let (tracks, warning, auto_separate) = match chart.song_file() {
                                Some(song) => {
                                    if let Some(stems) = crate::stems::load_cached(&song) {
                                        (stems, None, None)
                                    } else {
                                        match Track::read(song.clone()) {
                                            Ok(track) => (vec![track], None, Some(song)),
                                            Err(error) => (
                                                Vec::new(),
                                                Some(format!("音频载入失败 · {error}")),
                                                None,
                                            ),
                                        }
                                    }
                                }
                                None => (Vec::new(), None, None),
                            };
                            (chart, tracks, warning, auto_separate)
                        })
                        .await;
                    Ok::<_, String>(Some(result))
                }
                .await;
                let _ = cx.update(|window, app| {
                    let _ = editor.update(app, |editor, cx| {
                        editor.job = None;
                        match result {
                            Ok(Some((chart, tracks, warning, auto_separate))) => {
                                editor.use_chart(chart, tracks, !new, window, cx);
                                editor.message = warning.map(Into::into);
                                window.focus(&editor.board_focus);
                                if let Some(song) = auto_separate {
                                    editor.start_auto_separate(song, cx);
                                }
                            }
                            Ok(None) => (),
                            Err(error) => {
                                editor.message = Some(format!("打开谱面失败 · {error}").into())
                            }
                        }
                        cx.notify();
                    });
                });
            })
            .detach();
    }

    fn start_auto_separate(&mut self, audio: PathBuf, cx: &mut Context<Self>) {
        let generation = self.track_generation;
        self.separating_generation = Some(generation);
        self.audio_progress = Some(AudioProgress {
            ratio: Some(0.0),
            stage: "准备分离音轨".into(),
        });
        let (progress_tx, progress_rx) = async_channel::unbounded::<crate::stems::StemProgress>();
        cx.spawn(async move |editor, cx| {
            while let Ok(progress) = progress_rx.recv().await {
                let keep_going = editor
                    .update(cx, |editor, cx| {
                        if editor.track_generation != generation
                            || editor.separating_generation != Some(generation)
                        {
                            return false;
                        }
                        editor.audio_progress = Some(AudioProgress {
                            ratio: Some(progress.ratio),
                            stage: progress.stage.into(),
                        });
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        })
        .detach();
        let background = cx.background_executor().clone();
        cx.spawn(async move |editor, cx| {
            let result = background
                .spawn(async move {
                    crate::stems::separate(&audio, |progress| {
                        let _ = progress_tx.try_send(progress);
                    })
                })
                .await;
            let _ = editor.update(cx, |editor, cx| {
                if editor.separating_generation == Some(generation) {
                    editor.separating_generation = None;
                    editor.audio_progress = None;
                }
                if editor.track_generation != generation {
                    cx.notify();
                    return;
                }
                match result {
                    Ok(tracks) => {
                        let all_muted = editor.all_tracks_muted();
                        editor.tracks = tracks.into();
                        editor.muted_tracks = vec![all_muted; editor.tracks.len()];
                        let duration = editor.duration();
                        editor.time = editor.time.min(duration);
                        editor.wave_view.clamp(duration);
                        if editor.playing {
                            editor.sync_audio();
                        }
                    }
                    Err(error) => {
                        if editor.message.is_none() {
                            editor.message = Some(format!("自动分离音轨失败 · {error}").into());
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.dirty {
            return;
        }
        self.save_chart(false, window, cx);
    }

    fn save_as(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save_chart(true, window, cx);
    }

    fn save_chart(&mut self, save_as: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.job.is_some() {
            return;
        }
        let Some(chart) = &self.chart else { return };
        let direct_path = (!save_as).then(|| chart.path.clone()).flatten();
        let picker = if direct_path.is_none() {
            let directory = chart
                .path
                .as_deref()
                .and_then(Path::parent)
                .map(Path::to_path_buf)
                .or_else(|| std::env::current_dir().ok())
                .unwrap_or_else(|| PathBuf::from("."));
            let filename = chart
                .path
                .as_deref()
                .and_then(Path::file_name)
                .and_then(|name| name.to_str())
                .unwrap_or("chart_edited.json");
            Some(cx.prompt_for_new_path(&directory, Some(filename)))
        } else {
            None
        };
        let source = chart.source.clone();
        let renderer = self.preview.renderer.clone();
        let background = cx.background_executor().clone();
        self.job = Some(Job::Save);
        self.show_wheel = false;
        self.saved = None;
        let editor = cx.weak_entity();
        window
            .spawn(cx, async move |cx| {
                let target = if let Some(path) = direct_path {
                    Ok(Some(path))
                } else {
                    match picker.expect("save picker").await {
                        Ok(Ok(path)) => Ok(path),
                        Ok(Err(error)) => Err(error.to_string()),
                        Err(_) => Err("无法打开保存对话框".into()),
                    }
                };
                let result = match target {
                    Ok(Some(path)) => {
                        if chart::is_py_chart(&path) {
                            match renderer.format_py(&source).await {
                                Ok(content) => {
                                    background
                                        .spawn(async move {
                                            chart::write_text(&path, &content)?;
                                            Ok(Some(path))
                                        })
                                        .await
                                }
                                Err(error) => Err(error),
                            }
                        } else {
                            background
                                .spawn(async move {
                                    chart::write_document(&path, &source)?;
                                    Ok(Some(path))
                                })
                                .await
                        }
                    }
                    Ok(None) => Ok(None),
                    Err(error) => Err(error),
                };
                let _ = cx.update(|window, app| {
                    let _ = editor.update(app, |editor, cx| {
                        editor.job = None;
                        match result {
                            Ok(Some(path)) => {
                                if let Some(chart) = &mut editor.chart {
                                    if chart.source["settings"]["song"]
                                        .as_str()
                                        .is_none_or(|title| title.trim().is_empty())
                                        && let Some(title) = path.file_stem()
                                    {
                                        chart.title = title.to_string_lossy().into_owned();
                                    }
                                    editor.recent_charts = state::save_last_chart(&path);
                                    chart.path = Some(path);
                                }
                                window.set_window_title(&editor.window_title());
                                editor.history.mark_saved();
                                editor.dirty = editor.history.is_dirty();
                                editor.message = None;
                                let saved = (save_as, Instant::now());
                                editor.saved = Some(saved);
                                let timer =
                                    cx.background_executor().timer(Duration::from_millis(1200));
                                cx.spawn(async move |editor, cx| {
                                    timer.await;
                                    let _ = editor.update(cx, |editor, cx| {
                                        if editor.saved == Some(saved) {
                                            editor.saved = None;
                                            cx.notify();
                                        }
                                    });
                                })
                                .detach();
                            }
                            Ok(None) => (),
                            Err(error) => {
                                editor.message = Some(format!("保存谱面失败 · {error}").into())
                            }
                        }
                        cx.notify();
                    });
                });
            })
            .detach();
        cx.notify();
    }

    fn duration(&self) -> f64 {
        let chart_duration = self.chart.as_ref().map_or(0.0, |chart| chart.duration);
        self.tracks
            .iter()
            .map(|track| track.duration)
            .fold(chart_duration, f64::max)
    }

    pub(super) fn is_track_muted(&self, index: usize) -> bool {
        self.muted_tracks.get(index).copied().unwrap_or(false)
    }

    pub(super) fn all_tracks_muted(&self) -> bool {
        !self.tracks.is_empty() && (0..self.tracks.len()).all(|index| self.is_track_muted(index))
    }

    fn toggle_track_mute(&mut self, index: usize, cx: &mut Context<Self>) {
        if index >= self.tracks.len() {
            return;
        }
        if self.muted_tracks.len() != self.tracks.len() {
            self.muted_tracks.resize(self.tracks.len(), false);
        }
        self.muted_tracks[index] = !self.muted_tracks[index];
        if self.playing && self.speed > 0 && !matches!(self.drag, Some(Drag::Scrub(_))) {
            self.audio.set_muted(&self.muted_tracks);
        }
        cx.notify();
    }

    fn toggle_all_tracks_mute(&mut self, cx: &mut Context<Self>) {
        if self.tracks.is_empty() {
            return;
        }
        let target = !self.all_tracks_muted();
        self.muted_tracks = vec![target; self.tracks.len()];
        if self.playing && self.speed > 0 && !matches!(self.drag, Some(Drag::Scrub(_))) {
            self.audio.set_muted(&self.muted_tracks);
        }
        cx.notify();
    }

    fn sync_audio(&mut self) {
        self.last_frame = None;
        if self.playing && self.speed > 0 && !matches!(self.drag, Some(Drag::Scrub(_))) {
            self.audio.play(
                &self.tracks,
                &self.muted_tracks,
                self.time,
                f32::from(self.speed) / 100.0,
            );
        } else {
            self.audio.stop();
        }
    }

    fn pause(&mut self) {
        self.playing = false;
        self.sync_audio();
    }

    fn toggle_play(&mut self, cx: &mut Context<Self>) {
        if self.chart.is_none() {
            return;
        }
        self.playing = !self.playing;
        if self.playing {
            self.show_wheel = false;
            if self.time >= self.duration() {
                self.seek(0.0);
                let duration = self.duration();
                self.wave_view.ensure_visible(self.time, duration, 0.0);
            }
        }
        self.sync_audio();
        cx.notify();
    }

    fn rewind(&mut self, cx: &mut Context<Self>) {
        if self.chart.is_none() {
            return;
        }
        self.show_wheel = false;
        self.seek(0.0);
        let duration = self.duration();
        self.wave_view.ensure_visible(self.time, duration, 0.0);
        self.sync_audio();
        cx.notify();
    }

    fn seek_end(&mut self, cx: &mut Context<Self>) {
        if self.chart.is_none() {
            return;
        }
        self.show_wheel = false;
        let duration = self.duration();
        self.seek(duration);
        self.wave_view.ensure_visible(self.time, duration, 1.0);
        self.pause();
        cx.notify();
    }

    fn toggle_tile_numbers(&mut self, cx: &mut Context<Self>) {
        if self.chart.is_none() || self.playtest {
            return;
        }
        self.show_tile_numbers = !self.show_tile_numbers;
        cx.notify();
    }

    fn toggle_preview_camera(&mut self, cx: &mut Context<Self>) {
        if self.chart.is_none() || self.playtest {
            return;
        }
        if self.preview_camera {
            self.sync_free_camera();
        } else {
            self.preview_camera = true;
            self.show_wheel = false;
        }
        cx.notify();
    }

    fn sync_free_camera(&mut self) {
        if !self.preview_camera {
            return;
        }
        let bounds = self.areas[Surface::Board as usize].get();
        if let Some(view) = self.preview.camera
            && let Some(camera) = board::free_camera_from_view(view, bounds)
        {
            self.camera = camera;
        }
        self.preview_camera = false;
    }

    fn toggle_playtest(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.chart.is_none() {
            return;
        }
        self.playtest = !self.playtest;
        self.show_wheel = false;
        self.preview.restart();
        window.focus(&self.focus);
        cx.notify();
    }

    fn advance(&mut self, window: &mut Window) {
        self.advance_logo(window);
        self.advance_reload(window);
        if self.is_reloading() {
            return;
        }
        if !self.playing || self.speed == 0 || matches!(self.drag, Some(Drag::Scrub(_))) {
            return;
        }
        let now = Instant::now();
        let Some(previous) = self.last_frame.replace(now) else {
            window.request_animation_frame();
            return;
        };
        let dt = (now - previous).as_secs_f64();
        let duration = self.duration();
        let next = self.time + dt * f64::from(self.speed) / 100.0;
        let ended = next >= duration;
        let Some(chart) = &self.chart else { return };
        let previous_floor = chart.floor_at(self.time);
        self.time = next.min(duration);
        self.wave_view.ensure_visible(self.time, duration, 0.15);
        let floor = chart.floor_at(self.time);
        if self.tracks.is_empty() && floor != previous_floor && !chart.steps[floor].midspin {
            self.audio.hit(floor.is_multiple_of(4));
        }
        if !self.preview_camera && !self.playtest && self.drag.is_none() {
            let follow = 1.0 - (-7.7 * dt as f32).exp();
            for (center, target) in self.camera.center.iter_mut().zip(chart.steps[floor].center) {
                *center += (target - *center) * follow;
            }
        }
        if ended {
            self.pause();
        } else {
            window.request_animation_frame();
        }
    }

    fn advance_logo(&mut self, window: &Window) {
        let target = if self.logo_hovered && self.job.is_none() && !self.is_reloading() {
            1.0
        } else {
            0.0
        };
        if (self.logo_hover_t - target).abs() <= 1e-4 {
            self.logo_hover_t = target;
            self.logo_hover_at = None;
            return;
        }
        let now = Instant::now();
        let dt = self
            .logo_hover_at
            .replace(now)
            .map_or(0.0, |previous| (now - previous).as_secs_f32());
        let step = (dt / 0.18).min(1.0);
        if self.logo_hover_t < target {
            self.logo_hover_t = (self.logo_hover_t + step).min(target);
        } else {
            self.logo_hover_t = (self.logo_hover_t - step).max(target);
        }
        if (self.logo_hover_t - target).abs() > 1e-4 {
            window.request_animation_frame();
        } else {
            self.logo_hover_t = target;
            self.logo_hover_at = None;
        }
    }

    fn seek(&mut self, time: f64) {
        self.time = time.clamp(0.0, self.duration());
        if self.playtest {
            self.preview.restart();
        }
        if let Some(chart) = &self.chart {
            self.camera.center = chart.steps[chart.floor_at(self.time)].center;
        }
    }

    fn jump(&mut self, floor: usize, cx: &mut Context<Self>) {
        if let Some(chart) = &self.chart {
            self.selected = floor.min(chart.steps.len() - 1);
            self.show_wheel = false;
            let step = &chart.steps[self.selected];
            self.time = step.time.max(0.0);
            self.camera.center = step.center;
            let duration = self.duration();
            self.wave_view.ensure_visible(self.time, duration, 0.5);
            self.preview.restart();
            self.sync_audio();
            cx.notify();
        }
    }

    fn edit_direction(&mut self, angle: u16, cx: &mut Context<Self>) {
        if self.job.is_some() || self.playtest {
            return;
        }
        self.sync_free_camera();
        if let Some(chart) = &self.chart
            && let Some(source) = chart.redirected(self.selected, angle)
        {
            self.apply_chart(source, EditTransition::Edit { jump: None }, cx);
        }
    }

    fn append_tile(&mut self, cx: &mut Context<Self>) {
        if self.job.is_some() || self.playtest {
            return;
        }
        self.sync_free_camera();
        if let Some(chart) = &self.chart {
            self.apply_chart(
                chart.extended(),
                EditTransition::Edit {
                    jump: Some(chart.steps.len()),
                },
                cx,
            );
        }
    }

    fn undo(&mut self, cx: &mut Context<Self>) {
        if self.job.is_some() || self.playtest || self.chart.is_none() {
            return;
        }
        if let Some(source) = self.history.peek_undo() {
            self.apply_chart(source, EditTransition::Undo, cx);
        }
    }

    fn redo(&mut self, cx: &mut Context<Self>) {
        if self.job.is_some() || self.playtest || self.chart.is_none() {
            return;
        }
        if let Some(source) = self.history.peek_redo() {
            self.apply_chart(source, EditTransition::Redo, cx);
        }
    }

    fn apply_chart(&mut self, source: Value, transition: EditTransition, cx: &mut Context<Self>) {
        let path = self.chart.as_ref().and_then(|chart| chart.path.clone());
        let previous_selected = self.selected;
        self.job = Some(Job::Edit);
        let renderer = self.preview.renderer.clone();
        cx.spawn(async move |editor, cx| {
            let result = renderer.compile(&source, path.as_deref()).await;
            let _ = editor.update(cx, |editor, cx| {
                editor.job = None;
                match result {
                    Ok(steps) => {
                        let chart = Chart::from_source(source, path, steps);
                        let restored = if let Some(previous) = &editor.chart {
                            match transition {
                                EditTransition::Edit { .. } => {
                                    editor.history.record(&previous.source, previous_selected);
                                    None
                                }
                                EditTransition::Undo => editor
                                    .history
                                    .commit_undo(&previous.source, previous_selected),
                                EditTransition::Redo => editor
                                    .history
                                    .commit_redo(&previous.source, previous_selected),
                            }
                        } else {
                            None
                        };
                        editor.chart = Some(chart);
                        let duration = editor.duration();
                        editor.wave_view.clamp(duration);
                        editor.dirty = editor.history.is_dirty();
                        editor.saved = None;
                        editor.message = None;
                        editor.replace_preview_chart(None, cx);
                        match transition {
                            EditTransition::Edit { jump: Some(floor) } => {
                                let chart = editor.chart.as_ref().unwrap();
                                editor.selected = floor.min(chart.steps.len() - 1);
                                editor.camera.center = chart.steps[editor.selected].center;
                                editor.time = editor.time.min(editor.duration());
                                editor.show_wheel = true;
                            }
                            EditTransition::Edit { jump: None } => {
                                let chart = editor.chart.as_ref().unwrap();
                                editor.selected = editor.selected.min(chart.steps.len() - 1);
                                editor.time = editor.time.min(editor.duration());
                            }
                            EditTransition::Undo | EditTransition::Redo => {
                                let chart = editor.chart.as_ref().unwrap();
                                let target = restored.unwrap_or(editor.selected);
                                editor.selected = target.min(chart.steps.len() - 1);
                                editor.time = editor.time.min(editor.duration());
                                if !editor.playing {
                                    editor.camera.center = chart.steps[editor.selected].center;
                                } else {
                                    editor.sync_audio();
                                }
                            }
                        }
                    }
                    Err(error) => editor.message = Some(error.into()),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_reloading() {
            return;
        }
        let key = event.keystroke.key.as_str();
        let modifiers = event.keystroke.modifiers;
        if (modifiers.control || modifiers.platform) && !modifiers.alt {
            match key {
                "n" if !event.is_held && !modifiers.shift => {
                    self.file_action(FileAction::New, window, cx)
                }
                "o" if !event.is_held && !modifiers.shift => {
                    self.file_action(FileAction::Open(None), window, cx)
                }
                "s" if !event.is_held && modifiers.shift => self.save_as(window, cx),
                "s" if !event.is_held => self.save(window, cx),
                "z" if modifiers.shift => self.redo(cx),
                "z" => self.undo(cx),
                "y" if !modifiers.shift => self.redo(cx),
                _ => return,
            }
        } else if !modifiers.alt {
            match key {
                "tab" => {
                    if modifiers.shift {
                        window.focus_prev();
                    } else {
                        window.focus_next();
                    }
                }
                "space" => {
                    if !event.is_held {
                        self.toggle_play(cx);
                    }
                }
                "home" if !modifiers.shift => {
                    if !event.is_held {
                        self.rewind(cx);
                    }
                }
                "end" if !modifiers.shift => {
                    if !event.is_held {
                        self.seek_end(cx);
                    }
                }
                "escape" if self.recent_menu_open => {
                    self.recent_menu_open = false;
                    cx.notify();
                }
                "escape" if self.playtest => self.toggle_playtest(window, cx),
                "escape" if self.show_wheel => {
                    self.show_wheel = false;
                    cx.notify();
                }
                _ if self.playtest
                    && !event.is_held
                    && !modifiers.shift
                    && self.playing
                    && self.speed > 0 =>
                {
                    self.preview.input(key, self.time, "Down");
                    self.audio.hit(true);
                    cx.notify();
                }
                _ if self.playtest => return,
                "left" if self.board_focus.is_focused(window) => {
                    self.jump(self.selected.saturating_sub(1), cx)
                }
                "right" if self.board_focus.is_focused(window) => self.jump(self.selected + 1, cx),
                "+" | "=" if self.board_focus.is_focused(window) => self.zoom(true, cx),
                "-" if self.board_focus.is_focused(window) => self.zoom(false, cx),
                _ => {
                    let Some(&(_, angle)) = DIRECTIONS
                        .iter()
                        .find(|(letter, _)| key.eq_ignore_ascii_case(&letter.to_string()))
                    else {
                        return;
                    };
                    self.edit_direction(angle, cx);
                }
            }
        } else {
            return;
        }
        window.prevent_default();
        cx.stop_propagation();
    }

    fn key_up(&mut self, event: &KeyUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.is_reloading() {
            return;
        }
        if self.playtest
            && self.playing
            && self.speed > 0
            && !matches!(event.keystroke.key.as_str(), "space" | "home" | "end")
        {
            self.preview.input(&event.keystroke.key, self.time, "Up");
            cx.notify();
        }
    }

    fn zoom(&mut self, inward: bool, cx: &mut Context<Self>) {
        if self.playtest {
            return;
        }
        self.sync_free_camera();
        self.camera.scale =
            (self.camera.scale * if inward { 1.12 } else { 0.89 }).clamp(24.0, 130.0);
        cx.notify();
    }

    fn zoom_wave(&mut self, inward: bool, position: Point<Pixels>, cx: &mut Context<Self>) {
        let duration = self.duration();
        let bounds = self.areas[Surface::Waves as usize].get();
        if duration <= 0.0 || bounds.size.width <= px(0.0) {
            return;
        }
        let anchor =
            f64::from(((position.x - bounds.origin.x) / bounds.size.width).clamp(0.0, 1.0));
        let factor = if inward { 1.25 } else { 0.8 };
        self.wave_view.zoom_at(factor, anchor, duration);
        cx.notify();
    }

    fn pan_wave(&mut self, delta_ratio: f64, cx: &mut Context<Self>) {
        let duration = self.duration();
        if duration <= 0.0 || self.wave_view.zoom <= 1.0 {
            return;
        }
        self.wave_view.pan(delta_ratio, duration);
        cx.notify();
    }

    fn begin_scrub(&mut self, surface: Surface, position: Point<Pixels>, cx: &mut Context<Self>) {
        self.drag = Some(Drag::Scrub(surface));
        self.show_wheel = false;
        self.sync_audio();
        self.scrub(surface, position, cx);
    }

    fn scrub(&mut self, surface: Surface, position: Point<Pixels>, cx: &mut Context<Self>) {
        let bounds = self.areas[surface as usize].get();
        if bounds.size.width <= px(0.0) {
            return;
        }
        let padding = if matches!(surface, Surface::Speed | Surface::Position) {
            px(SLIDER_THUMB / 2.0)
        } else {
            px(0.0)
        };
        let span = (bounds.size.width - padding * 2.0).max(px(1.0));
        let ratio = f64::from(((position.x - bounds.origin.x - padding) / span).clamp(0.0, 1.0));
        match surface {
            Surface::Speed => self.speed = (ratio * 20.0).round() as u8 * 5,
            Surface::Position => {
                let duration = self.duration();
                self.seek(ratio * duration);
                self.wave_view.ensure_visible(self.time, duration, 0.5);
            }
            Surface::Waves => {
                let duration = self.duration();
                self.seek(self.wave_view.time_at(ratio, duration));
            }
            Surface::Board => (),
        }
        cx.notify();
    }

    fn begin_resize(
        &mut self,
        split: Split,
        position: Point<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let initial = self.panels.current(split, window.viewport_size());
        self.drag = Some(Drag::Resize {
            split,
            origin: position,
            initial,
        });
        self.wave_hover = None;
        cx.notify();
    }

    fn pointer_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let resizing = matches!(self.drag, Some(Drag::Resize { .. }));
        let bounds = self.areas[Surface::Waves as usize].get();
        let hover = (!resizing
            && bounds.size.width > px(0.0)
            && bounds.contains(&event.position)
            && self.chart.is_some())
        .then(|| (event.position.x - bounds.origin.x) / bounds.size.width);
        if self.wave_hover != hover {
            self.wave_hover = hover;
            cx.notify();
        }
        if !event.dragging() {
            match self.drag.take() {
                Some(Drag::Scrub(_)) => {
                    self.sync_audio();
                    cx.notify();
                }
                Some(Drag::Resize { .. }) => cx.notify(),
                _ => (),
            }
            return;
        }
        match &mut self.drag {
            Some(Drag::Pan {
                origin,
                last,
                moved,
            }) => {
                let offset = event.position - *origin;
                let moved_now = offset.x.abs() + offset.y.abs() > px(3.0);
                *moved |= moved_now;
                if *moved {
                    if !self.playtest {
                        let bounds = self.areas[Surface::Board as usize].get();
                        if self.preview_camera {
                            if let Some(view) = self.preview.camera
                                && let Some(camera) = board::free_camera_from_view(view, bounds)
                            {
                                self.camera = camera;
                            }
                            self.preview_camera = false;
                        }
                        let delta = event.position - *last;
                        self.camera.center[0] -= f32::from(delta.x) / self.camera.scale;
                        self.camera.center[1] -= f32::from(delta.y) / self.camera.scale;
                        *last = event.position;
                        cx.notify();
                    }
                }
            }
            Some(Drag::Scrub(surface)) => {
                let surface = *surface;
                self.scrub(surface, event.position, cx);
            }
            Some(Drag::Resize {
                split,
                origin,
                initial,
            }) => {
                let split = *split;
                let delta = event.position - *origin;
                let initial = *initial;
                self.panels
                    .resize(split, initial, delta, window.viewport_size());
                cx.notify();
            }
            None => (),
        }
    }

    fn pointer_up(&mut self, event: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        match self.drag.take() {
            Some(Drag::Pan { moved: false, .. }) if !self.playtest => {
                let bounds = self.areas[Surface::Board as usize].get();
                let picked = self.chart.as_ref().and_then(|chart| {
                    bounds.contains(&event.position).then(|| {
                        if self.preview_camera
                            && let Some(view) = self.preview.camera
                        {
                            board::pick_view(view, &chart.steps, bounds, event.position)
                        } else {
                            self.camera.pick(&chart.steps, bounds, event.position)
                        }
                    })?
                });
                if let Some(floor) = picked {
                    self.selected = floor;
                    if !self.playing {
                        self.sync_free_camera();
                        self.show_wheel = true;
                    } else {
                        self.show_wheel = false;
                    }
                } else {
                    self.show_wheel = false;
                }
            }
            Some(Drag::Scrub(surface)) => {
                self.scrub(surface, event.position, cx);
                self.sync_audio();
            }
            None => return,
            _ => (),
        }
        cx.notify();
    }
}

fn picker_options(title: &'static str) -> PathPromptOptions {
    PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: Some(title.into()),
    }
}

fn picked_paths(
    response: Option<gpui::Result<Option<Vec<PathBuf>>>>,
) -> Result<Option<Vec<PathBuf>>, String> {
    match response {
        Some(Ok(paths)) => Ok(paths.filter(|paths| !paths.is_empty())),
        Some(Err(error)) => Err(error.to_string()),
        None => Err("无法打开文件选择对话框".into()),
    }
}

#[cfg(target_os = "windows")]
fn find_release_script() -> Option<PathBuf> {
    let search = |start: &Path| {
        start.ancestors().find_map(|dir| {
            let direct = dir.join("release.cmd");
            if direct.is_file() {
                return Some(direct);
            }
            let nested = dir.join("editor").join("release.cmd");
            nested.is_file().then_some(nested)
        })
    };
    if let Ok(exe) = std::env::current_exe()
        && let Some(parent) = exe.parent()
        && let Some(found) = search(parent)
    {
        return Some(found);
    }
    if let Ok(cwd) = std::env::current_dir()
        && let Some(found) = search(&cwd)
    {
        return Some(found);
    }
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("release.cmd");
    manifest.is_file().then_some(manifest)
}

#[cfg(test)]
mod tests {
    use gpui::{point, px, size};

    use super::{PanelSizes, Split};

    #[test]
    fn panel_sizes_clamp_and_resize_along_each_axis() {
        let viewport = size(px(1440.0), px(900.0));
        let mut panels = PanelSizes::default();

        let initial_inspector = panels.current(Split::Inspector, viewport);
        panels.resize(
            Split::Inspector,
            initial_inspector,
            point(px(-80.0), px(0.0)),
            viewport,
        );
        assert!(
            (panels.current(Split::Inspector, viewport) - (initial_inspector + 80.0)).abs() < 1e-4
        );

        panels.resize(
            Split::Inspector,
            initial_inspector,
            point(px(5000.0), px(0.0)),
            viewport,
        );
        assert!(panels.current(Split::Inspector, viewport) >= crate::theme::scaled(180.0));

        let initial_timeline = panels.current(Split::Timeline, viewport);
        panels.resize(
            Split::Timeline,
            initial_timeline,
            point(px(0.0), px(-60.0)),
            viewport,
        );
        assert!(
            (panels.current(Split::Timeline, viewport) - (initial_timeline + 60.0)).abs() < 1e-4
        );

        let initial_legend = panels.current(Split::Legend, viewport);
        panels.resize(
            Split::Legend,
            initial_legend,
            point(px(50.0), px(0.0)),
            viewport,
        );
        assert!((panels.current(Split::Legend, viewport) - (initial_legend + 50.0)).abs() < 1e-4);
    }
}
