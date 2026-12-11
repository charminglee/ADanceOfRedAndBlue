use std::{
    cell::{Cell, RefCell},
    collections::BTreeSet,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui::{
    App, AppContext, Bounds, ClipboardItem, Context, Entity, FocusHandle, KeyDownEvent, KeyUpEvent,
    MouseButton, MouseMoveEvent, MouseUpEvent, PathPromptOptions, Pixels, Point, PromptButton,
    PromptLevel, SharedString, Size, Subscription, Window, point, px, size,
};
use serde_json::Value;

use crate::{
    audio::{BeatSound, Playback, Track},
    board::{self, Camera, DIRECTIONS},
    chart::{self, Chart, TileSnapshot},
    convert,
    project::{AdrbProject, EmbeddedAudio, EmbeddedCover, ProjectMetadata},
    timeline::TimelineView,
};

mod board_preview;
mod bookmarks;
mod build_modal;
pub(crate) mod code_editor;
mod history;
pub(crate) mod mcp_api;
mod metadata_modal;
mod reload;
pub(crate) mod state;
mod text_field;
mod tile_inspector;
mod titlebar;
mod view;

use board_preview::BoardPreview;
use code_editor::{CodeEditor, CodeEditorEvent, CodeSyntax};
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum InspectorTab {
    Tile,
    Project,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ViewportMode {
    Chart,
    ChartData,
    Shader,
}

pub(super) enum ChartDataStatus {
    Synced,
    Compiling,
    Applied,
    Error(SharedString),
}

pub(super) enum ShaderCompileStatus {
    Default,
    Compiling,
    Applied(String),
    Error(SharedString),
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
    BoxSelect {
        origin: Point<Pixels>,
        current: Point<Pixels>,
        moved: bool,
        additive: bool,
        range: bool,
    },
    Scrub(Surface),
    Bookmark(bookmarks::BookmarkDrag),
    ParamScrub {
        key: tile_inspector::ParamFieldKey,
        origin: Point<Pixels>,
        initial: f64,
        step: f64,
        px_per_step: f32,
        integer: bool,
        moved: bool,
    },
    Resize {
        split: Split,
        origin: Point<Pixels>,
        initial: f32,
    },
}

#[derive(Clone, Copy)]
pub(super) struct TrackContextMenu {
    pub(super) position: Point<Pixels>,
    pub(super) target_floor: usize,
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
    Audio,
    Cover,
    Shader,
}

pub(crate) struct LoadedProject {
    pub(crate) chart: Chart,
    pub(crate) metadata: ProjectMetadata,
    pub(crate) audio: Option<EmbeddedAudio>,
    pub(crate) cover: Option<EmbeddedCover>,
    pub(crate) shader: Option<String>,
    pub(crate) shader_result: Result<Option<String>, String>,
    pub(crate) tracks: Vec<Track>,
    pub(crate) auto_separate: Option<PathBuf>,
    pub(crate) warning: Option<String>,
    pub(crate) saved: bool,
    pub(crate) suggested_dir: Option<PathBuf>,
    pub(crate) suggested_stem: Option<String>,
    pub(crate) recent_path: Option<PathBuf>,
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
    titlebar: titlebar::NativeTitlebar,
    drag: Option<Drag>,
    panels: PanelSizes,
    inspector_tab: InspectorTab,
    viewport_mode: ViewportMode,
    chart_data_editor: Entity<CodeEditor>,
    chart_data_status: ChartDataStatus,
    chart_data_seq: u64,
    chart_data_dirty: bool,
    _chart_data_subscription: Subscription,
    shader_editor: Entity<CodeEditor>,
    shader_status: ShaderCompileStatus,
    shader_compile_seq: u64,
    shader_compile_pending: bool,
    _shader_subscription: Subscription,
    window_state_seq: u64,
    window_restore_pending: bool,
    last_window_state: Option<state::WindowState>,
    _window_bounds_subscription: Subscription,
    wave_hover: Option<f32>,
    wave_view: TimelineView,
    timeline_cache: Rc<RefCell<crate::timeline::TimelineCache>>,
    camera: Camera,
    chart: Option<Chart>,
    project_meta: ProjectMetadata,
    project_audio: Option<EmbeddedAudio>,
    project_cover: Option<EmbeddedCover>,
    project_dirty: bool,
    suggested_save_dir: Option<PathBuf>,
    suggested_save_stem: Option<String>,
    available_worlds: Vec<crate::builder::py_literal::WorldInfo>,
    metadata_form: Option<metadata_modal::MetadataForm>,
    build_modal: Option<build_modal::BuildModal>,
    tile_inspector: tile_inspector::TileInspectorState,
    preview: BoardPreview,
    selected: usize,
    selected_floors: BTreeSet<usize>,
    selection_anchor: Option<usize>,
    pending_selection: Option<(usize, BTreeSet<usize>)>,
    tile_clipboard: Option<Vec<TileSnapshot>>,
    tile_events_clipboard: Option<Vec<Value>>,
    track_menu: Option<TrackContextMenu>,
    bookmark_menu: Option<bookmarks::BookmarkMenu>,
    started_at: Instant,
    show_wheel: bool,
    show_tile_numbers: bool,
    show_perf: bool,
    perf_idle_scheduled: bool,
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
    playtest_opening: Option<(f64, usize)>,
    dirty: bool,
    job: Option<Job>,
    saved: Option<(bool, Instant)>,
    recent_charts: Vec<PathBuf>,
    recent_titles: Vec<Option<String>>,
    recent_menu_open: bool,
    recent_anchor: Rc<Cell<Bounds<Pixels>>>,
    logo_hovered: bool,
    logo_hover_t: f32,
    logo_hover_at: Option<Instant>,
    reload: Option<reload::ReloadState>,
    mcp_state: crate::mcp::McpState,
    mcp_copied_at: Option<Instant>,
    resource_sync_error: Option<SharedString>,
    message: Option<SharedString>,
    ime_enabled: Option<bool>,
}

impl Editor {
    pub fn new(
        resource_sync_error: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus);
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
        let chart_data_editor = cx.new(|cx| {
            CodeEditor::new(
                "chart-data-editor",
                CodeSyntax::Json,
                code_editor::JSON_PLACEHOLDER,
                cx,
            )
        });
        let chart_data_subscription =
            cx.subscribe(&chart_data_editor, |editor, _, event: &CodeEditorEvent, cx| {
                match event {
                    CodeEditorEvent::Changed => {
                        if editor.chart.is_some() {
                            editor.chart_data_dirty = true;
                            editor.schedule_chart_data_apply(cx);
                            cx.notify();
                        }
                    }
                    CodeEditorEvent::ApplyNow => {
                        editor.apply_chart_data_now(cx);
                    }
                }
            });
        let shader_editor = cx.new(|cx| {
            CodeEditor::new(
                "shader-code-editor",
                CodeSyntax::Glsl,
                code_editor::SHADER_PLACEHOLDER,
                cx,
            )
        });
        let shader_subscription =
            cx.subscribe(&shader_editor, |editor, _, event: &CodeEditorEvent, cx| {
                match event {
                    CodeEditorEvent::Changed => {
                        if editor.chart.is_some() {
                            editor.project_dirty = true;
                            editor.sync_dirty();
                            editor.saved = None;
                        }
                        editor.schedule_shader_compile(cx);
                        cx.notify();
                    }
                    CodeEditorEvent::ApplyNow => {
                        editor.compile_shader_now(cx);
                    }
                }
            });
        let tile_inspector = tile_inspector::TileInspectorState::new(window, cx);
        let window_bounds_subscription =
            cx.observe_window_bounds(window, |editor, window, cx| {
                editor.schedule_window_state_save(window, cx);
            });
        let mut editor = Self {
            focus,
            board_focus: cx.focus_handle().tab_stop(true),
            areas: std::array::from_fn(|_| Rc::new(Cell::new(Bounds::default()))),
            titlebar: titlebar::NativeTitlebar::new(window),
            drag: None,
            panels: PanelSizes::default(),
            inspector_tab: InspectorTab::Tile,
            viewport_mode: ViewportMode::Chart,
            chart_data_editor,
            chart_data_status: ChartDataStatus::Synced,
            chart_data_seq: 0,
            chart_data_dirty: false,
            _chart_data_subscription: chart_data_subscription,
            shader_editor,
            shader_status: ShaderCompileStatus::Default,
            shader_compile_seq: 0,
            shader_compile_pending: false,
            _shader_subscription: shader_subscription,
            window_state_seq: 0,
            window_restore_pending: false,
            last_window_state: state::window_state(),
            _window_bounds_subscription: window_bounds_subscription,
            wave_hover: None,
            wave_view: TimelineView::default(),
            timeline_cache: Rc::new(RefCell::new(crate::timeline::TimelineCache::default())),
            camera: Camera {
                center: [0.0, 0.0],
                scale: 66.0,
            },
            chart: None,
            project_meta: ProjectMetadata::new_blank(),
            project_audio: None,
            project_cover: None,
            project_dirty: false,
            suggested_save_dir: None,
            suggested_save_stem: None,
            available_worlds: crate::builder::load_available_worlds(),
            metadata_form: None,
            build_modal: None,
            tile_inspector,
            preview: BoardPreview::new(window, cx),
            selected: 0,
            selected_floors: BTreeSet::new(),
            selection_anchor: None,
            pending_selection: None,
            tile_clipboard: None,
            tile_events_clipboard: None,
            track_menu: None,
            bookmark_menu: None,
            started_at: Instant::now(),
            show_wheel: false,
            show_tile_numbers: false,
            show_perf: false,
            perf_idle_scheduled: false,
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
            playtest_opening: None,
            dirty: false,
            job: None,
            saved: None,
            recent_charts: state::recent_charts(),
            recent_titles: Vec::new(),
            recent_menu_open: false,
            recent_anchor: Rc::new(Cell::new(Bounds::default())),
            logo_hovered: false,
            logo_hover_t: 0.0,
            logo_hover_at: None,
            reload: None,
            mcp_state: crate::mcp::McpState::Starting,
            mcp_copied_at: None,
            resource_sync_error: resource_sync_error.map(Into::into),
            message,
            ime_enabled: None,
        };
        editor.sync_ime(window, cx);
        editor
    }

    pub(super) fn copy_mcp_endpoint(&mut self, cx: &mut Context<Self>) {
        let Some(endpoint) = self.mcp_state.endpoint().map(str::to_owned) else {
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(endpoint));
        let copied_at = Instant::now();
        self.mcp_copied_at = Some(copied_at);
        let timer = cx.background_executor().timer(Duration::from_millis(1400));
        cx.spawn(async move |editor, cx| {
            timer.await;
            let _ = editor.update(cx, |editor, cx| {
                if editor.mcp_copied_at == Some(copied_at) {
                    editor.mcp_copied_at = None;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    fn set_error(&mut self, text: impl Into<SharedString>) {
        self.message = Some(text.into());
    }

    fn clear_message(&mut self) {
        self.message = None;
    }

    fn sync_dirty(&mut self) {
        self.dirty = self.history.is_dirty() || self.project_dirty;
    }

    fn set_inspector_tab(&mut self, tab: InspectorTab, cx: &mut Context<Self>) {
        if self.inspector_tab != tab {
            self.inspector_tab = tab;
            cx.notify();
        }
    }

    pub(super) fn set_viewport_mode(
        &mut self,
        mode: ViewportMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.viewport_mode == mode {
            return;
        }
        let previous = self.viewport_mode;
        if previous == ViewportMode::ChartData && self.chart_data_dirty {
            self.apply_chart_data_now(cx);
        } else if previous == ViewportMode::Shader && self.shader_compile_pending {
            self.compile_shader_now(cx);
        }
        self.viewport_mode = mode;
        if mode != ViewportMode::Chart {
            self.set_playtest(false);
            self.preview.renderer.set_playback(None);
        }
        self.show_wheel = false;
        match mode {
            ViewportMode::Chart => {
                window.focus(&self.board_focus);
            }
            ViewportMode::ChartData => {
                let focus = self.chart_data_editor.read(cx).focus_handle().clone();
                window.focus(&focus);
            }
            ViewportMode::Shader => {
                let focus = self.shader_editor.read(cx).focus_handle().clone();
                window.focus(&focus);
            }
        }
        cx.notify();
    }

    fn is_code_editor_focused(&self, window: &Window, cx: &Context<Self>) -> bool {
        match self.viewport_mode {
            ViewportMode::Chart => false,
            ViewportMode::ChartData => self.chart_data_editor.read(cx).focus_handle().is_focused(window),
            ViewportMode::Shader => self.shader_editor.read(cx).focus_handle().is_focused(window),
        }
    }

    fn is_text_input_focused(&self, window: &Window, cx: &Context<Self>) -> bool {
        if let Some(form) = self.metadata_form.as_ref() {
            return form.is_focused(window, cx);
        }
        if self.build_modal.is_some() {
            return false;
        }
        self.is_code_editor_focused(window, cx) || self.is_tile_inspector_focused(window, cx)
    }

    pub(super) fn sync_ime(&mut self, window: &Window, cx: &Context<Self>) {
        let enabled = self.is_text_input_focused(window, cx);
        if self.ime_enabled == Some(enabled) {
            return;
        }
        if let Some(raw_hwnd) = state::window_hwnd_raw(window) {
            crate::windows_integration::set_ime_enabled(
                windows::Win32::Foundation::HWND(raw_hwnd as _),
                enabled,
            );
            self.ime_enabled = Some(enabled);
        }
    }

    fn sync_chart_data_editor(&mut self, reset: bool, cx: &mut Context<Self>) {
        self.chart_data_seq += 1;
        self.chart_data_dirty = false;
        self.chart_data_status = ChartDataStatus::Synced;
        let text = self
            .chart
            .as_ref()
            .map(|chart| chart::format_chart_json(&chart.source))
            .unwrap_or_default();
        self.chart_data_editor.update(cx, |editor, cx| {
            if reset {
                editor.reset_text(text, cx);
            } else {
                editor.sync_text(text, cx);
            }
        });
    }

    fn schedule_chart_data_apply(&mut self, cx: &mut Context<Self>) {
        self.chart_data_seq += 1;
        let seq = self.chart_data_seq;
        let timer = cx.background_executor().timer(Duration::from_millis(350));
        cx.spawn(async move |editor, cx| {
            timer.await;
            let _ = editor.update(cx, |editor, cx| {
                if editor.chart_data_seq == seq {
                    editor.apply_chart_data_now(cx);
                }
            });
        })
        .detach();
    }

    pub(super) fn apply_chart_data_now(&mut self, cx: &mut Context<Self>) {
        let Some(current_chart) = &self.chart else {
            return;
        };
        let path = current_chart.path.clone();
        let text = self.chart_data_editor.read(cx).text().to_owned();
        self.chart_data_seq += 1;
        let seq = self.chart_data_seq;

        let parsed: Value = match serde_json::from_str(&text) {
            Ok(value) => value,
            Err(error) => {
                let line = error.line();
                let column = error.column();
                self.chart_data_editor
                    .update(cx, |ed, cx| ed.set_error_line((line > 0).then_some(line), cx));
                self.chart_data_status =
                    ChartDataStatus::Error(format!("第 {line} 行第 {column} 列 · {error}").into());
                cx.notify();
                return;
            }
        };
        if !parsed.is_object() {
            self.chart_data_editor
                .update(cx, |ed, cx| ed.set_error_line(Some(1), cx));
            self.chart_data_status = ChartDataStatus::Error("谱面数据根节点必须是 JSON 对象".into());
            cx.notify();
            return;
        }
        if current_chart.source == parsed {
            self.chart_data_dirty = false;
            self.chart_data_status = ChartDataStatus::Synced;
            self.chart_data_editor
                .update(cx, |ed, cx| ed.set_error_line(None, cx));
            cx.notify();
            return;
        }

        self.chart_data_status = ChartDataStatus::Compiling;
        let renderer = self.preview.renderer.clone();
        let previous_selected = self.selected;
        cx.spawn(async move |editor, cx| {
            let result = renderer.compile(&parsed, path.as_deref()).await;
            let _ = editor.update(cx, |editor, cx| {
                if editor.chart_data_seq != seq {
                    return;
                }
                match result {
                    Ok(geometry) => {
                        let mut chart = Chart::from_source(parsed, path, geometry);
                        chart.title = editor.project_meta.display_title(&chart.title).to_owned();
                        if let Some(previous) = &editor.chart {
                            editor.history.record(&previous.source, previous_selected);
                        }
                        editor.chart = Some(chart);
                        let duration = editor.duration();
                        editor.wave_view.clamp(duration);
                        if let Some(chart) = &editor.chart {
                            editor.selected = editor.selected.min(chart.steps.len());
                            editor
                                .selected_floors
                                .retain(|&floor| floor <= chart.steps.len());
                            editor.time = editor.time.min(duration);
                        }
                        editor.sync_dirty();
                        editor.saved = None;
                        editor.clear_message();
                        editor.replace_preview_chart(None, cx);
                        editor.sync_tile_inspector(cx);
                        editor.chart_data_dirty = false;
                        editor.chart_data_status = ChartDataStatus::Applied;
                        editor
                            .chart_data_editor
                            .update(cx, |ed, cx| ed.set_error_line(None, cx));
                    }
                    Err(error) => {
                        editor.chart_data_status =
                            ChartDataStatus::Error(format!("谱面编译失败 · {error}").into());
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn format_chart_data(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.chart.is_none() {
            return;
        }
        let text = self.chart_data_editor.read(cx).text().to_owned();
        match serde_json::from_str::<Value>(&text) {
            Ok(value) => {
                let formatted = chart::format_chart_json(&value);
                self.chart_data_editor
                    .update(cx, |ed, cx| ed.replace_all(&formatted, cx));
                self.apply_chart_data_now(cx);
            }
            Err(error) => {
                let line = error.line();
                let column = error.column();
                self.chart_data_editor
                    .update(cx, |ed, cx| ed.set_error_line((line > 0).then_some(line), cx));
                self.chart_data_status =
                    ChartDataStatus::Error(format!("第 {line} 行第 {column} 列 · {error}").into());
            }
        }
        let focus = self.chart_data_editor.read(cx).focus_handle().clone();
        window.focus(&focus);
        cx.notify();
    }

    fn schedule_shader_compile(&mut self, cx: &mut Context<Self>) {
        self.shader_compile_seq += 1;
        self.shader_compile_pending = true;
        let seq = self.shader_compile_seq;
        let timer = cx.background_executor().timer(Duration::from_millis(280));
        cx.spawn(async move |editor, cx| {
            timer.await;
            let _ = editor.update(cx, |editor, cx| {
                if editor.shader_compile_seq == seq {
                    editor.compile_shader_now(cx);
                }
            });
        })
        .detach();
    }

    pub(super) fn compile_shader_now(&mut self, cx: &mut Context<Self>) {
        let source = self.shader_editor.read(cx).text().to_owned();
        let line_count = self.shader_editor.read(cx).line_count();
        self.shader_compile_seq += 1;
        self.shader_compile_pending = false;
        let seq = self.shader_compile_seq;

        let is_empty = source.trim().is_empty();
        if !matches!(self.preview.startup, Some(Ok(()))) {
            if is_empty {
                self.shader_status = ShaderCompileStatus::Default;
                self.shader_editor
                    .update(cx, |se, cx| se.set_error_line(None, cx));
            }
            cx.notify();
            return;
        }

        self.shader_status = ShaderCompileStatus::Compiling;
        let renderer = self.preview.renderer.clone();
        let payload = (!is_empty).then_some(source);
        cx.spawn(async move |editor, cx| {
            let result = renderer.set_background_shader(payload).await;
            let _ = editor.update(cx, |editor, cx| {
                if editor.shader_compile_seq != seq {
                    return;
                }
                match result {
                    Ok(Some(entry)) => {
                        editor.shader_status = ShaderCompileStatus::Applied(entry);
                        editor
                            .shader_editor
                            .update(cx, |se, cx| se.set_error_line(None, cx));
                        editor.preview.bump_shader_revision();
                    }
                    Ok(None) => {
                        editor.shader_status = ShaderCompileStatus::Default;
                        editor
                            .shader_editor
                            .update(cx, |se, cx| se.set_error_line(None, cx));
                        editor.preview.bump_shader_revision();
                    }
                    Err(error) => {
                        let line = crate::preview::extract_error_line(&error, line_count);
                        editor
                            .shader_editor
                            .update(cx, |se, cx| se.set_error_line(line, cx));
                        editor.shader_status = ShaderCompileStatus::Error(error.into());
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn import_shader_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.job.is_some() || self.is_reloading() {
            return;
        }
        self.job = Some(Job::Shader);
        let picker = cx.prompt_for_paths(picker_options("导入背景着色器代码（.h、.glsl、.frag）"));
        let background = cx.background_executor().clone();
        let editor = cx.weak_entity();
        window
            .spawn(cx, async move |cx| {
                let picked = picked_paths(picker.await.ok())
                    .map(|paths| paths.and_then(|items| items.into_iter().next()));
                let loaded = match picked {
                    Ok(Some(path)) => background
                        .spawn(async move {
                            std::fs::read_to_string(&path)
                                .map_err(|error| format!("读取着色器文件失败（{}）· {error}", path.display()))
                        })
                        .await
                        .map(Some),
                    Ok(None) => Ok(None),
                    Err(error) => Err(format!("选择着色器文件失败 · {error}")),
                };
                let _ = cx.update(|window, app| {
                    let _ = editor.update(app, |editor, cx| {
                        editor.job = None;
                        match loaded {
                            Ok(Some(content)) => {
                                editor.shader_editor.update(cx, |se, cx| se.replace_all(&content, cx));
                                editor.compile_shader_now(cx);
                                let focus = editor.shader_editor.read(cx).focus_handle().clone();
                                window.focus(&focus);
                            }
                            Ok(None) => (),
                            Err(error) => editor.set_error(error),
                        }
                        cx.notify();
                    });
                });
            })
            .detach();
        cx.notify();
    }

    pub(super) fn insert_shader_template(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.shader_editor.update(cx, |se, cx| {
            se.replace_all(code_editor::DEFAULT_BACKGROUND_TEMPLATE, cx);
        });
        self.compile_shader_now(cx);
        let focus = self.shader_editor.read(cx).focus_handle().clone();
        window.focus(&focus);
        cx.notify();
    }

    fn has_blocking_overlay(&self) -> bool {
        self.is_reloading()
            || self.metadata_form.is_some()
            || self.build_modal.is_some()
            || self.recent_menu_open
    }

    pub(super) fn open_metadata_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.chart.is_none() || self.job.is_some() || self.is_reloading() {
            return;
        }
        self.pause();
        self.drag = None;
        self.wave_hover = None;
        self.show_wheel = false;
        self.recent_menu_open = false;
        self.available_worlds = crate::builder::load_available_worlds();
        let settings = self
            .chart
            .as_ref()
            .and_then(|chart| chart.source.get("settings"))
            .and_then(Value::as_object);
        self.metadata_form = Some(metadata_modal::MetadataForm::open(
            &self.project_meta,
            settings,
            &self.available_worlds,
            window,
            cx,
        ));
        cx.notify();
    }

    fn focus_active_viewport(&self, window: &mut Window, cx: &Context<Self>) {
        match self.viewport_mode {
            ViewportMode::Chart => window.focus(&self.board_focus),
            ViewportMode::ChartData => {
                let focus = self.chart_data_editor.read(cx).focus_handle().clone();
                window.focus(&focus);
            }
            ViewportMode::Shader => {
                let focus = self.shader_editor.read(cx).focus_handle().clone();
                window.focus(&focus);
            }
        }
    }

    pub(super) fn close_metadata_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.metadata_form.take().is_some() {
            self.focus_active_viewport(window, cx);
            cx.notify();
        }
    }

    pub(super) fn commit_metadata_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = self.metadata_form.take() else {
            return;
        };
        let meta_changed = form.apply_to(&mut self.project_meta, cx);
        let mut settings_source = None;
        if let Some(chart) = &self.chart {
            let mut next_source = chart.source.clone();
            if let Some(settings) = next_source
                .as_object_mut()
                .and_then(|root| {
                    root.entry("settings")
                        .or_insert_with(|| Value::Object(serde_json::Map::new()))
                        .as_object_mut()
                })
            {
                let settings_changed = form.apply_settings_to(settings, cx);
                if settings_changed {
                    if meta_changed {
                        if self.project_meta.artist.is_empty() {
                            settings.remove("artist");
                        } else {
                            settings.insert(
                                "artist".into(),
                                Value::String(self.project_meta.artist.clone()),
                            );
                        }
                    }
                    settings_source = Some(next_source);
                }
            }
        }
        if meta_changed {
            if let Some(chart) = &mut self.chart {
                if settings_source.is_none()
                    && let Some(settings) =
                        chart.source.get_mut("settings").and_then(Value::as_object_mut)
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
        }
        if let Some(next_source) = settings_source {
            self.apply_chart(next_source, EditTransition::Edit { jump: None }, cx);
        }
        self.focus_active_viewport(window, cx);
        cx.notify();
    }

    pub(super) fn open_add_world_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.metadata_form.is_some() {
            let dialog = metadata_modal::AddWorldDialog::open(window, cx);
            if let Some(form) = self.metadata_form.as_mut() {
                form.world_dropdown_open = false;
                form.add_world_dialog = Some(dialog);
            }
            cx.notify();
        }
    }

    pub(super) fn close_add_world_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(form) = self.metadata_form.as_mut()
            && form.add_world_dialog.take().is_some()
        {
            window.focus(form.title.read(cx).focus_handle());
            cx.notify();
        }
    }

    pub(super) fn commit_add_world_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dialog_ref = self
            .metadata_form
            .as_ref()
            .and_then(|form| form.add_world_dialog.as_ref());
        let Some((world_name, world_id)) = dialog_ref.map(|dialog| {
            (
                dialog.name.read(cx).text().trim().to_owned(),
                dialog.id.read(cx).text().trim().to_owned(),
            )
        }) else {
            return;
        };

        match crate::builder::add_world_to_repo(&world_id, &world_name) {
            Ok(worlds) => {
                self.available_worlds = worlds.clone();
                if let Some(form) = self.metadata_form.as_mut() {
                    form.worlds = worlds;
                    form.selected_world = world_id;
                    form.add_world_dialog = None;
                    form.world_dropdown_open = false;
                    window.focus(form.title.read(cx).focus_handle());
                }
            }
            Err(err) => {
                if let Some(dialog) = self
                    .metadata_form
                    .as_mut()
                    .and_then(|form| form.add_world_dialog.as_mut())
                {
                    dialog.error = Some(err);
                }
            }
        }
        cx.notify();
    }

    pub(super) fn import_audio_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.chart.is_none() || self.job.is_some() || self.is_reloading() {
            return;
        }
        self.job = Some(Job::Audio);
        let picker = cx.prompt_for_paths(picker_options("选择原曲音频（.ogg、.wav、.mp3、.flac）"));
        let editor = cx.weak_entity();
        window
            .spawn(cx, async move |cx| {
                let picked = picked_paths(picker.await.ok())
                    .map(|paths| paths.and_then(|items| items.into_iter().next()));
                let _ = cx.update(|_, app| {
                    let _ = editor.update(app, |editor, cx| {
                        editor.job = None;
                        match picked {
                            Ok(Some(path)) => editor.import_audio_path(path, cx),
                            Ok(None) => (),
                            Err(error) => editor.set_error(format!("选择音频失败 · {error}")),
                        }
                        cx.notify();
                    });
                });
            })
            .detach();
        cx.notify();
    }

    pub(super) fn import_audio_path(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.chart.is_none() || self.job.is_some() || self.is_reloading() {
            return;
        }
        self.pause();
        self.job = Some(Job::Audio);
        let background = cx.background_executor().clone();
        let editor = cx.weak_entity();
        cx.spawn(async move |_, cx| {
            let result = background
                .spawn(async move {
                    let embedded = EmbeddedAudio::from_file(&path)?;
                    let cached_path = embedded.materialize_cached()?;
                    let (tracks, auto_separate) = if let Some(stems) =
                        crate::stems::load_cached(&cached_path)
                    {
                        (stems, None)
                    } else {
                        let track = Track::read(cached_path.clone())?;
                        (vec![track], Some(cached_path))
                    };
                    Ok::<_, String>((embedded, tracks, auto_separate))
                })
                .await;
            let _ = editor.update(cx, |editor, cx| {
                editor.job = None;
                match result {
                    Ok((embedded, tracks, auto_separate)) => {
                        let filename = embedded.meta.filename.clone();
                        editor.project_meta.audio = Some(embedded.meta.clone());
                        editor.project_meta.touch();
                        editor.project_audio = Some(embedded);
                        if let Some(chart) = &mut editor.chart
                            && let Some(settings) =
                                chart.source.get_mut("settings").and_then(Value::as_object_mut)
                        {
                            settings.insert("song_filename".into(), Value::String(filename.clone()));
                        }
                        editor.sync_chart_data_editor(false, cx);
                        editor.tracks = tracks.into();
                        editor.muted_tracks = vec![false; editor.tracks.len()];
                        editor.track_generation += 1;
                        editor.separating_generation = None;
                        editor.audio_progress = None;
                        let duration = editor.duration();
                        editor.time = editor.time.min(duration);
                        editor.wave_view.reset(duration);
                        editor.project_dirty = true;
                        editor.sync_dirty();
                        editor.saved = None;
                        editor.clear_message();
                        if let Some(song) = auto_separate {
                            editor.start_auto_separate(song, cx);
                        }
                    }
                    Err(error) => editor.set_error(format!("导入音频失败 · {error}")),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn remove_audio(&mut self, cx: &mut Context<Self>) {
        if self.chart.is_none() || self.job.is_some() || self.is_reloading() {
            return;
        }
        if self.project_audio.is_none() && self.tracks.is_empty() {
            return;
        }
        self.pause();
        self.project_audio = None;
        self.project_meta.audio = None;
        self.project_meta.touch();
        if let Some(chart) = &mut self.chart
            && let Some(settings) = chart.source.get_mut("settings").and_then(Value::as_object_mut)
        {
            settings.insert("song_filename".into(), Value::String(String::new()));
        }
        self.sync_chart_data_editor(false, cx);
        self.tracks = Arc::from([]);
        self.muted_tracks.clear();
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
    }

    pub(super) fn import_cover_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.chart.is_none() || self.job.is_some() || self.is_reloading() {
            return;
        }
        self.job = Some(Job::Cover);
        let picker = cx.prompt_for_paths(picker_options("选择选曲封面图片（.png）"));
        let editor = cx.weak_entity();
        window
            .spawn(cx, async move |cx| {
                let picked = picked_paths(picker.await.ok())
                    .map(|paths| paths.and_then(|items| items.into_iter().next()));
                let _ = cx.update(|_, app| {
                    let _ = editor.update(app, |editor, cx| {
                        editor.job = None;
                        match picked {
                            Ok(Some(path)) => editor.import_cover_path(path, cx),
                            Ok(None) => (),
                            Err(error) => editor.set_error(format!("选择封面图片失败 · {error}")),
                        }
                        cx.notify();
                    });
                });
            })
            .detach();
        cx.notify();
    }

    pub(super) fn import_cover_path(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.chart.is_none() || self.job.is_some() || self.is_reloading() {
            return;
        }
        self.job = Some(Job::Cover);
        let background = cx.background_executor().clone();
        let editor = cx.weak_entity();
        cx.spawn(async move |_, cx| {
            let result = background
                .spawn(async move { EmbeddedCover::from_file(&path) })
                .await;
            let _ = editor.update(cx, |editor, cx| {
                editor.job = None;
                match result {
                    Ok(embedded) => {
                        editor.project_meta.cover = Some(embedded.meta.clone());
                        editor.project_meta.touch();
                        editor.project_cover = Some(embedded);
                        editor.project_dirty = true;
                        editor.sync_dirty();
                        editor.saved = None;
                        editor.clear_message();
                    }
                    Err(error) => editor.set_error(format!("导入封面失败 · {error}")),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn remove_cover(&mut self, cx: &mut Context<Self>) {
        if self.chart.is_none() || self.job.is_some() || self.is_reloading() {
            return;
        }
        if self.project_cover.is_none() && self.project_meta.cover.is_none() {
            return;
        }
        self.project_cover = None;
        self.project_meta.cover = None;
        self.project_meta.touch();
        self.project_dirty = true;
        self.sync_dirty();
        self.saved = None;
        self.clear_message();
        cx.notify();
    }

    pub fn confirm_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.job.is_some() || self.is_build_running() {
            return false;
        }
        if !self.dirty {
            self.save_window_state_now(window, cx);
            return true;
        }
        self.file_action(FileAction::Close, window, cx);
        false
    }

    pub(crate) fn set_window_restore_pending(&mut self, pending: bool) {
        self.window_restore_pending = pending;
    }

    pub(crate) fn finish_window_restore(&mut self, window: &Window, cx: &App) {
        self.window_restore_pending = false;
        if let Some(current) = state::window_state_from_window(window, cx) {
            self.last_window_state = Some(current);
        }
    }

    pub(super) fn save_window_state_now(&mut self, window: &Window, cx: &App) {
        if self.window_restore_pending {
            return;
        }
        let Some(next) = state::window_state_from_window(window, cx) else {
            return;
        };
        if self.last_window_state.as_ref() == Some(&next) {
            return;
        }
        self.window_state_seq = self.window_state_seq.wrapping_add(1);
        state::save_window_state(&next);
        self.last_window_state = Some(next);
    }

    fn schedule_window_state_save(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.window_restore_pending {
            return;
        }
        let Some(next) = state::window_state_from_window(window, cx) else {
            return;
        };
        if self.last_window_state.as_ref() == Some(&next) {
            return;
        }
        self.window_state_seq = self.window_state_seq.wrapping_add(1);
        let seq = self.window_state_seq;
        let timer = cx.background_executor().timer(Duration::from_millis(350));
        cx.spawn(async move |editor, cx| {
            timer.await;
            let _ = editor.update(cx, |editor, _| {
                if editor.window_state_seq == seq && editor.last_window_state.as_ref() != Some(&next)
                {
                    state::save_window_state(&next);
                    editor.last_window_state = Some(next);
                }
            });
        })
        .detach();
    }

    pub fn open_path(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if chart::is_audio_file(&path) {
            if self.chart.is_some() {
                self.import_audio_path(path, cx);
            } else {
                self.set_error("请先新建或打开谱面，再拖入音频文件");
                cx.notify();
            }
            return;
        }
        if chart::is_cover_file(&path) {
            if self.chart.is_some() {
                self.import_cover_path(path, cx);
            } else {
                self.set_error("请先新建或打开谱面，再拖入封面图片");
                cx.notify();
            }
            return;
        }
        self.file_action(FileAction::Open(Some(path)), window, cx);
    }

    pub(super) fn toggle_recent_menu(&mut self, cx: &mut Context<Self>) {
        if self.job.is_some() || self.is_reloading() {
            return;
        }
        self.recent_menu_open = !self.recent_menu_open;
        if self.recent_menu_open {
            self.drag = None;
            self.wave_hover = None;
            self.recent_charts = state::recent_charts();
            self.recent_titles = self
                .recent_charts
                .iter()
                .map(|path| read_recent_title(path))
                .collect();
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

    pub(super) fn remove_recent_chart(&mut self, path: &Path, cx: &mut Context<Self>) {
        let previous_charts = std::mem::take(&mut self.recent_charts);
        let previous_titles = std::mem::take(&mut self.recent_titles);
        let updated = state::remove_recent_chart(path);
        self.recent_titles = updated
            .iter()
            .map(|item| {
                previous_charts
                    .iter()
                    .position(|existing| state::same_path(existing, item))
                    .and_then(|index| previous_titles.get(index))
                    .cloned()
                    .unwrap_or_else(|| read_recent_title(item))
            })
            .collect();
        self.recent_charts = updated;
        cx.notify();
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
            FileAction::Close => {
                self.save_window_state_now(window, cx);
                window.remove_window();
            }
            FileAction::Rebuild => self.start_fullscreen_reload(cx),
        }
        cx.notify();
    }

    pub(super) fn window_title(&self) -> String {
        match &self.chart {
            Some(chart) => format!(
                "ADRB Editor - {}",
                self.project_meta.display_title(&chart.title)
            ),
            None => "ADRB Editor".to_owned(),
        }
    }

    fn use_project(
        &mut self,
        loaded: LoadedProject,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.playing = false;
        self.audio.stop();
        self.time = 0.0;
        self.speed = 100;
        self.last_frame = None;
        self.playtest = false;
        self.playtest_opening = None;
        self.selected = 0;
        self.selected_floors.clear();
        self.selection_anchor = None;
        self.pending_selection = None;
        self.track_menu = None;
        self.bookmark_menu = None;
        self.drag = None;
        self.show_wheel = !loaded.saved && loaded.chart.steps.len() <= 1;
        self.preview_camera = loaded.saved || loaded.chart.steps.len() > 1;
        self.metadata_form = None;
        self.history.reset(loaded.saved);
        self.project_dirty = !loaded.saved;
        self.project_meta = loaded.metadata;
        if self.project_meta.world.trim().is_empty()
            && let Some(stem) = loaded
                .chart
                .path
                .as_deref()
                .and_then(Path::file_stem)
                .and_then(|s| s.to_str())
        {
            let module_path = format!("adrb_scripts.lib.charts.{stem}");
            if let Some(world) = self
                .available_worlds
                .iter()
                .find(|w| w.charts.iter().any(|(_, m)| m == &module_path))
            {
                self.project_meta.world = world.id.clone();
            }
        }
        self.project_audio = loaded.audio;
        self.project_cover = loaded.cover;
        self.suggested_save_dir = loaded.suggested_dir;
        self.suggested_save_stem = loaded.suggested_stem;
        self.camera = Camera {
            center: loaded.chart.steps[0].center,
            scale: 66.0,
        };
        if let Some(path) = loaded.recent_path.as_deref() {
            self.recent_charts = state::save_last_chart(path);
        }
        self.chart = Some(loaded.chart);
        window.set_window_title(&self.window_title());
        self.replace_preview_chart(Some(window), cx);
        self.sync_chart_data_editor(true, cx);
        self.shader_compile_seq += 1;
        self.shader_compile_pending = false;
        let shader_text = loaded.shader.unwrap_or_default();
        self.shader_editor.update(cx, |se, cx| {
            se.reset_text(shader_text, cx);
        });
        let line_count = self.shader_editor.read(cx).line_count();
        match loaded.shader_result {
            Ok(Some(entry)) => {
                self.shader_status = ShaderCompileStatus::Applied(entry);
                self.shader_editor
                    .update(cx, |se, cx| se.set_error_line(None, cx));
            }
            Ok(None) => {
                self.shader_status = ShaderCompileStatus::Default;
                self.shader_editor
                    .update(cx, |se, cx| se.set_error_line(None, cx));
            }
            Err(error) => {
                let line = crate::preview::extract_error_line(&error, line_count);
                self.shader_editor
                    .update(cx, |se, cx| se.set_error_line(line, cx));
                self.shader_status = ShaderCompileStatus::Error(error.into());
            }
        }
        self.preview.bump_shader_revision();
        self.tracks = loaded.tracks.into();
        self.muted_tracks = vec![false; self.tracks.len()];
        let duration = self.duration();
        self.wave_view.reset(duration);
        self.track_generation += 1;
        self.separating_generation = None;
        self.audio_progress = None;
        self.sync_dirty();
        self.saved = None;
        self.message = loaded.warning.map(Into::into);
        self.sync_tile_inspector(cx);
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
        self.metadata_form = None;
        self.shader_compile_seq += 1;
        self.shader_compile_pending = false;
        self.pause();
        let picker = (!new && path.is_none()).then(|| {
            cx.prompt_for_paths(picker_options(
                "打开工程或导入谱面（.adrb、.adofai、.json、.txt、.py）",
            ))
        });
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

                    if let Some(path) = path {
                        let stem = path
                            .file_stem()
                            .and_then(|stem| stem.to_str())
                            .map(str::to_owned);

                        if chart::is_adrb_project(&path) {
                            let path_for_read = path.clone();
                            let project = background
                                .spawn(async move { AdrbProject::read(&path_for_read) })
                                .await?;
                            let converted =
                                convert::convert_imported_chart(&project.chart, stem.as_deref())?;
                            let geometry = renderer.compile(&converted.data, Some(&path)).await?;
                            let _ = renderer.set_background_shader(None).await;
                            let shader_result = match project.shader.clone() {
                                Some(code) if !code.trim().is_empty() => {
                                    renderer.set_background_shader(Some(code)).await
                                }
                                _ => Ok(None),
                            };
                            let mut chart =
                                Chart::from_source(converted.data, Some(path.clone()), geometry);
                            chart.title = project.metadata.display_title(&chart.title).to_owned();
                            let metadata = project.metadata;
                            let audio = project.audio;
                            let cover = project.cover;
                            let shader = project.shader;
                            let loaded = background
                                .spawn(async move {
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
                                        saved: true,
                                        suggested_dir: path.parent().map(Path::to_path_buf),
                                        suggested_stem: stem,
                                        recent_path: Some(path),
                                    }
                                })
                                .await;
                            return Ok::<_, String>(Some(loaded));
                        }

                        if chart::is_py_chart(&path) {
                            let raw_source = renderer.read_py(&path).await?;
                            let converted =
                                convert::convert_imported_chart(&raw_source, stem.as_deref())?;
                            let geometry = renderer.compile(&converted.data, Some(&path)).await?;
                            let shader_result = renderer.set_background_shader(None).await;
                            let mut metadata =
                                ProjectMetadata::from_imported_source(&raw_source, Some(&path));
                            let mut chart =
                                Chart::from_source(converted.data, Some(path.clone()), geometry);
                            chart.title = metadata.display_title(&chart.title).to_owned();
                            let song_candidate = chart::song_file_from_source(&raw_source, &path);
                            let loaded = background
                                .spawn(async move {
                                    let (audio, tracks, warning, auto_separate) =
                                        load_external_song(song_candidate, &mut metadata);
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
                                        saved: true,
                                        suggested_dir: path.parent().map(Path::to_path_buf),
                                        suggested_stem: stem,
                                        recent_path: Some(path),
                                    }
                                })
                                .await;
                            return Ok::<_, String>(Some(loaded));
                        }

                        // 导入 .adofai / .json / .txt：在导入时即用 Rust 完成 ADRB 谱面转换。
                        let path_for_read = path.clone();
                        let raw_source = background
                            .spawn(async move { chart::read_document(&path_for_read) })
                            .await?;
                        let mut metadata =
                            ProjectMetadata::from_imported_source(&raw_source, Some(&path));
                        let song_candidate = chart::song_file_from_source(&raw_source, &path);
                        let converted =
                            convert::convert_imported_chart(&raw_source, stem.as_deref())?;
                        let geometry = renderer.compile(&converted.data, Some(&path)).await?;
                        let shader_result = renderer.set_background_shader(None).await;
                        let was_converted = converted.converted;
                        let chart_path = (!was_converted).then(|| path.clone());
                        let mut chart = Chart::from_source(converted.data, chart_path, geometry);
                        chart.title = metadata.display_title(&chart.title).to_owned();
                        let loaded = background
                            .spawn(async move {
                                let (audio, tracks, warning, auto_separate) =
                                    load_external_song(song_candidate, &mut metadata);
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
                                    saved: !was_converted,
                                    suggested_dir: path.parent().map(Path::to_path_buf),
                                    suggested_stem: stem,
                                    recent_path: (!was_converted).then_some(path),
                                }
                            })
                            .await;
                        return Ok::<_, String>(Some(loaded));
                    }

                    if new {
                        let source = chart::blank_source();
                        let geometry = renderer.compile(&source, None).await?;
                        let shader_result = renderer.set_background_shader(None).await;
                        let chart = Chart::from_source(source, None, geometry);
                        return Ok(Some(LoadedProject {
                            chart,
                            metadata: ProjectMetadata::new_blank(),
                            audio: None,
                            cover: None,
                            shader: None,
                            shader_result,
                            tracks: Vec::new(),
                            auto_separate: None,
                            warning: None,
                            saved: false,
                            suggested_dir: None,
                            suggested_stem: None,
                            recent_path: None,
                        }));
                    }

                    Ok(None)
                }
                .await;
                let _ = cx.update(|window, app| {
                    let _ = editor.update(app, |editor, cx| {
                        editor.job = None;
                        match result {
                            Ok(Some(loaded)) => {
                                let auto_separate = loaded.auto_separate.clone();
                                editor.use_project(loaded, window, cx);
                                editor.focus_active_viewport(window, cx);
                                if let Some(song) = auto_separate {
                                    editor.start_auto_separate(song, cx);
                                }
                            }
                            Ok(None) => (),
                            Err(error) => editor.set_error(format!("打开谱面失败 · {error}")),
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
                        editor.track_generation += 1;
                        let duration = editor.duration();
                        editor.time = editor.time.min(duration);
                        editor.wave_view.clamp(duration);
                        if editor.playing {
                            editor.sync_audio();
                        }
                    }
                    Err(error) => {
                        if editor.message.is_none() {
                            editor.set_error(format!("自动分离音轨失败 · {error}"));
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn can_save(&self) -> bool {
        self.dirty
            || self
                .chart
                .as_ref()
                .is_some_and(|chart| !chart.path.as_deref().is_some_and(chart::is_adrb_project))
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_save() {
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
        let direct_path = (!save_as)
            .then(|| chart.path.clone())
            .flatten()
            .filter(|path| chart::is_adrb_project(path));
        let picker = if direct_path.is_none() {
            let directory = chart
                .path
                .as_deref()
                .and_then(Path::parent)
                .map(Path::to_path_buf)
                .or_else(|| self.suggested_save_dir.clone())
                .or_else(|| std::env::current_dir().ok())
                .unwrap_or_else(|| PathBuf::from("."));
            let default_name = default_save_filename(
                chart.path.as_deref(),
                self.suggested_save_stem.as_deref(),
                &self.project_meta.title,
            );
            Some(cx.prompt_for_new_path(&directory, Some(&default_name)))
        } else {
            None
        };
        let source = chart.source.clone();
        let metadata = self.project_meta.clone();
        let audio = self.project_audio.clone();
        let cover = self.project_cover.clone();
        let shader_text = self.shader_editor.read(cx).text().to_owned();
        let shader = (!shader_text.trim().is_empty()).then_some(shader_text);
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
                        Ok(Ok(path)) => Ok(path.map(ensure_project_extension)),
                        Ok(Err(error)) => Err(error.to_string()),
                        Err(_) => Err("无法打开保存对话框".into()),
                    }
                };
                let result = match target {
                    Ok(Some(path)) => {
                        let project = AdrbProject {
                            metadata,
                            chart: source,
                            audio,
                            cover,
                            shader,
                        };
                        background
                            .spawn(async move {
                                project.write(&path)?;
                                Ok(Some(path))
                            })
                            .await
                    }
                    Ok(None) => Ok(None),
                    Err(error) => Err(error),
                };
                let _ = cx.update(|window, app| {
                    let _ = editor.update(app, |editor, cx| {
                        editor.job = None;
                        match result {
                            Ok(Some(path)) => {
                                editor.project_meta.touch();
                                if let Some(chart) = &mut editor.chart {
                                    let fallback = path
                                        .file_stem()
                                        .and_then(|s| s.to_str())
                                        .unwrap_or("未命名谱面");
                                    chart.title =
                                        editor.project_meta.display_title(fallback).to_owned();
                                    editor.recent_charts = state::save_last_chart(&path);
                                    editor.suggested_save_dir =
                                        path.parent().map(Path::to_path_buf);
                                    editor.suggested_save_stem = path
                                        .file_stem()
                                        .and_then(|s| s.to_str())
                                        .map(str::to_owned);
                                    chart.path = Some(path);
                                }
                                window.set_window_title(&editor.window_title());
                                editor.history.mark_saved();
                                editor.project_dirty = false;
                                editor.sync_dirty();
                                editor.clear_message();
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
                            Err(error) => editor.set_error(format!("保存工程失败 · {error}")),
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

    fn audio_start_time(&self) -> f64 {
        self.playtest_opening.map_or(0.0, |(time, _)| time)
    }

    fn sync_audio(&mut self) {
        self.last_frame = None;
        if self.playing
            && self.speed > 0
            && self.time >= self.audio_start_time()
            && !matches!(self.drag, Some(Drag::Scrub(_)))
        {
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
        self.preview.renderer.set_playback(None);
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

    fn toggle_perf(&mut self, cx: &mut Context<Self>) {
        self.show_perf = !self.show_perf;
        if self.show_perf {
            self.preview
                .perf
                .expire_if_idle(Instant::now(), self.preview.is_busy());
            self.schedule_perf_idle_refresh(cx);
        }
        cx.notify();
    }

    pub(super) fn schedule_perf_idle_refresh(&mut self, cx: &mut Context<Self>) {
        if !self.show_perf || self.perf_idle_scheduled || self.preview.is_busy() {
            return;
        }
        let Some(wait) = self.preview.perf.idle_wait(Instant::now()) else {
            return;
        };
        self.perf_idle_scheduled = true;
        let timer = cx.background_executor().timer(wait);
        cx.spawn(async move |editor, cx| {
            timer.await;
            let _ = editor.update(cx, |editor, cx| {
                editor.perf_idle_scheduled = false;
                if !editor.show_perf || editor.preview.is_busy() {
                    return;
                }
                if editor
                    .preview
                    .perf
                    .expire_if_idle(Instant::now(), editor.preview.is_busy())
                {
                    cx.notify();
                } else {
                    editor.schedule_perf_idle_refresh(cx);
                }
            });
        })
        .detach();
    }

    fn toggle_preview_camera(&mut self, cx: &mut Context<Self>) {
        if self.chart.is_none() || self.playtest {
            return;
        }
        if self.preview_camera {
            self.sync_free_camera();
        } else {
            self.preview_camera = true;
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
        self.set_playtest(!self.playtest);
        window.focus(&self.focus);
        cx.notify();
    }

    fn set_playtest(&mut self, enabled: bool) {
        if self.playtest == enabled {
            return;
        }
        self.playtest = enabled;
        self.bookmark_menu = None;
        if matches!(self.drag, Some(Drag::Bookmark(_))) {
            self.drag = None;
        }
        if enabled {
            self.preview_camera = true;
            self.start_playtest();
        } else {
            if let Some((start, _)) = self.playtest_opening.take() {
                self.time = self.time.max(start);
            }
            self.time = self.time.max(0.0);
            self.pause();
        }
        self.show_wheel = false;
        self.preview.restart();
    }

    fn start_playtest(&mut self) {
        let Some(chart) = &self.chart else { return };
        if self.time <= 0.0 || chart.steps.last().is_some_and(|step| self.time >= step.end) {
            self.time = chart
                .steps
                .iter()
                .find_map(|step| step.opening_origin)
                .unwrap_or(0.0);
        } else {
            let floor = chart.floor_at(self.time);
            let length = chart.steps[floor].count_in_length;
            if length > 0.0 {
                self.playtest_opening = Some((self.time, floor));
                self.time -= length;
            }
        }
        self.playing = true;
        self.sync_audio();
    }

    fn advance(&mut self, window: &mut Window, cx: &App) {
        self.advance_logo(window);
        self.advance_reload(window, cx);
        self.advance_build_modal(window);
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
        let start_audio = self.time < self.audio_start_time() && next >= self.audio_start_time();
        let ended = next >= duration;
        let Some(chart) = &self.chart else { return };
        let previous_floor = chart.floor_at(self.time);
        self.time = next.min(duration);
        self.wave_view.ensure_visible(self.time, duration, 0.15);
        let floor = chart.floor_at(self.time);
        let beat_sound = self.project_meta.beat_sound;
        let automatic_beat_sound = match beat_sound {
            BeatSound::Default => self.tracks.is_empty(),
            BeatSound::Off => false,
            _ => !self.playtest,
        };
        if automatic_beat_sound
            && self.time >= self.audio_start_time()
            && !start_audio
            && floor != previous_floor
            && chart.steps.get(floor).is_some_and(|step| !step.midspin)
        {
            self.audio.hit(beat_sound, floor.is_multiple_of(4));
        }
        if !self.preview_camera && !self.playtest && self.drag.is_none() {
            let follow = 1.0 - (-7.7 * dt as f32).exp();
            for (center, target) in self
                .camera
                .center
                .iter_mut()
                .zip(chart.tile_location(floor).0)
            {
                *center += (target - *center) * follow;
            }
        }
        if ended {
            self.pause();
        } else {
            if start_audio {
                self.sync_audio();
            }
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
        self.playtest_opening = None;
        self.time = time.clamp(0.0, self.duration());
        if self.playtest {
            self.preview.restart();
        }
        if let Some(chart) = &self.chart {
            self.camera.center = chart.tile_location(chart.floor_at(self.time)).0;
        }
    }

    fn step_beat(&mut self, direction: f64, cx: &mut Context<Self>) {
        let Some(step_seconds) = self.chart.as_ref().map(|chart| {
            let floor = chart.floor_at(self.time);
            let bpm = tile_inspector::effective_bpm_at_floor(&chart.source, floor);
            (60.0 / bpm) / 16.0
        }) else {
            return;
        };
        self.show_wheel = false;
        self.seek(self.time + direction * step_seconds);
        let duration = self.duration();
        self.wave_view.ensure_visible(self.time, duration, 0.2);
        self.sync_audio();
        cx.notify();
    }

    fn jump(&mut self, floor: usize, cx: &mut Context<Self>) {
        if let Some(chart) = &self.chart {
            self.selected = floor.min(chart.steps.len());
            self.show_wheel = false;
            let (center, time) = chart.tile_location(self.selected);
            self.playtest_opening = None;
            self.time = time.max(0.0);
            self.camera.center = center;
            let duration = self.duration();
            self.wave_view.ensure_visible(self.time, duration, 0.5);
            self.preview.restart();
            self.sync_audio();
            self.sync_tile_inspector(cx);
            cx.notify();
        }
    }

    fn select_floor(&mut self, floor: usize, cx: &mut Context<Self>) {
        let Some((floor, center)) = self.chart.as_ref().map(|chart| {
            let floor = floor.min(chart.steps.len());
            (floor, chart.tile_location(floor).0)
        }) else {
            return;
        };
        self.selected_floors.clear();
        self.selected_floors.insert(floor);
        self.selection_anchor = Some(floor);
        self.track_menu = None;
        self.jump(floor, cx);
        if !self.playing {
            if !self.preview_camera {
                self.camera.center = center;
            }
            self.show_wheel = true;
            cx.notify();
        }
    }

    fn select_current_floor(&mut self, cx: &mut Context<Self>) {
        self.track_menu = None;
        if self.chart.is_some() && self.show_wheel && !self.playing {
            self.jump(self.selected, cx);
            self.show_wheel = true;
            return;
        }
        let Some((floor, center)) = self.chart.as_ref().map(|chart| {
            let floor = chart.floor_at(self.time);
            (floor, chart.tile_location(floor).0)
        }) else {
            return;
        };
        self.selected_floors.clear();
        self.selected_floors.insert(floor);
        self.selection_anchor = Some(floor);
        self.jump(floor, cx);
        if !self.playing {
            if !self.preview_camera {
                self.camera.center = center;
            }
            self.show_wheel = true;
            cx.notify();
        }
    }

    pub(super) fn close_track_menu(&mut self, cx: &mut Context<Self>) {
        if self.track_menu.take().is_some() {
            cx.notify();
        }
    }

    pub(super) fn selection_box_bounds(&self) -> Option<Bounds<Pixels>> {
        let Some(Drag::BoxSelect {
            origin,
            current,
            moved: true,
            ..
        }) = self.drag
        else {
            return None;
        };
        Some(normalized_rect(origin, current))
    }

    fn pick_tile_at(&self, bounds: Bounds<Pixels>, position: Point<Pixels>) -> Option<usize> {
        board::pick_view(self.preview.camera?, &self.preview.tiles, bounds, position)
    }

    fn context_targets(&self) -> Vec<usize> {
        if !self.selected_floors.is_empty() {
            return self.selected_floors.iter().copied().collect();
        }
        if let Some(menu) = self.track_menu {
            return vec![menu.target_floor];
        }
        if self.chart.is_some() {
            return vec![self.selected];
        }
        Vec::new()
    }

    pub(super) fn can_copy_tile_events(&self) -> bool {
        self.chart.is_some() && !self.playtest && self.selected_floors.len() <= 1
    }

    pub(super) fn has_tile_clipboard(&self) -> bool {
        self.tile_clipboard.as_ref().is_some_and(|v| !v.is_empty())
    }

    pub(super) fn has_tile_events_clipboard(&self) -> bool {
        self.tile_events_clipboard.is_some()
    }

    pub(super) fn can_delete_selected_tiles(&self) -> bool {
        let Some(chart) = &self.chart else {
            return false;
        };
        if self.playtest || self.job.is_some() {
            return false;
        }
        let count = self
            .context_targets()
            .into_iter()
            .filter(|&floor| floor < chart.steps.len())
            .count();
        count > 0 && count < chart.steps.len()
    }

    pub(super) fn copy_selected_tiles(&mut self, cx: &mut Context<Self>) {
        let Some(chart) = &self.chart else {
            return;
        };
        let targets = self.context_targets();
        let snapshots: Vec<TileSnapshot> = targets
            .into_iter()
            .filter_map(|floor| chart.snapshot_tile(floor))
            .collect();
        if !snapshots.is_empty() {
            self.tile_clipboard = Some(snapshots);
        }
        self.track_menu = None;
        cx.notify();
    }

    pub(super) fn copy_selected_tile_events(&mut self, cx: &mut Context<Self>) {
        if !self.can_copy_tile_events() {
            return;
        }
        let Some(chart) = &self.chart else {
            return;
        };
        let floor = self
            .selected_floors
            .iter()
            .next()
            .copied()
            .or_else(|| self.track_menu.map(|m| m.target_floor))
            .unwrap_or(self.selected);
        self.tile_events_clipboard = Some(chart.tile_events(floor));
        self.track_menu = None;
        cx.notify();
    }

    pub(super) fn paste_tiles_after(&mut self, cx: &mut Context<Self>) {
        if self.job.is_some() || self.playtest {
            return;
        }
        let Some(tiles) = self.tile_clipboard.clone().filter(|v| !v.is_empty()) else {
            return;
        };
        let anchor = self
            .selected_floors
            .iter()
            .next_back()
            .copied()
            .or_else(|| self.track_menu.map(|m| m.target_floor))
            .unwrap_or(self.selected);
        let Some(chart) = &self.chart else { return };
        let insert_at = (anchor + 1).min(chart.steps.len());
        let count = tiles.len();
        let Some(source) = chart.insert_tiles_at(insert_at, &tiles) else {
            return;
        };
        let new_selection: BTreeSet<usize> = (insert_at..insert_at + count).collect();
        self.pending_selection = Some((insert_at, new_selection));
        self.track_menu = None;
        self.apply_chart(source, EditTransition::Edit { jump: None }, cx);
    }

    pub(super) fn paste_tile_events(&mut self, cx: &mut Context<Self>) {
        if self.job.is_some() || self.playtest {
            return;
        }
        let Some(actions) = self.tile_events_clipboard.clone() else {
            return;
        };
        let targets = self.context_targets();
        let Some(source) = self
            .chart
            .as_ref()
            .and_then(|chart| chart.apply_tile_events(&targets, &actions))
        else {
            return;
        };
        self.track_menu = None;
        self.apply_chart(source, EditTransition::Edit { jump: None }, cx);
    }

    pub(super) fn insert_tile_after(&mut self, cx: &mut Context<Self>) {
        if self.job.is_some() || self.playtest {
            return;
        }
        let anchor = self
            .selected_floors
            .iter()
            .next_back()
            .copied()
            .or_else(|| self.track_menu.map(|m| m.target_floor))
            .unwrap_or(self.selected);
        let Some(chart) = &self.chart else { return };
        let insert_at = (anchor + 1).min(chart.steps.len());
        let angle = chart
            .angle_at(anchor)
            .filter(|a| (*a - 999.0).abs() > 1e-6)
            .unwrap_or_else(|| chart.steps[anchor.min(chart.steps.len() - 1)].direction);
        let Some(source) = chart.insert_tiles_at(
            insert_at,
            &[TileSnapshot {
                angle,
                actions: Vec::new(),
            }],
        ) else {
            return;
        };
        self.pending_selection = Some((insert_at, BTreeSet::from([insert_at])));
        self.track_menu = None;
        self.apply_chart(source, EditTransition::Edit { jump: None }, cx);
    }

    pub(super) fn delete_selected_tiles(&mut self, cx: &mut Context<Self>) {
        if !self.can_delete_selected_tiles() {
            return;
        }
        let targets = self.context_targets();
        let next_focus = targets.first().copied().unwrap_or(0);
        let Some(source) = self
            .chart
            .as_ref()
            .and_then(|chart| chart.delete_tiles_set(&targets))
        else {
            return;
        };
        self.pending_selection = Some((next_focus, BTreeSet::from([next_focus])));
        self.track_menu = None;
        self.apply_chart(source, EditTransition::Edit { jump: None }, cx);
    }

    fn direction_wheel_floor(&self) -> Option<usize> {
        let end = self.chart.as_ref()?.steps.len();
        (self.show_wheel
            && self.viewport_mode == ViewportMode::Chart
            && !self.playtest
            && !self.playing
            && self.selected_floors.len() <= 1)
            .then(|| self.selected_floors.first().copied().unwrap_or(self.selected))
            .filter(|&floor| floor < end)
    }

    fn insert_tile_in_direction(&mut self, floor: usize, angle: u16, cx: &mut Context<Self>) {
        if self.job.is_some() || self.direction_wheel_floor() != Some(floor) {
            return;
        }
        if let Some(chart) = &self.chart
            && let Some(source) = chart.insert_tile_in_direction(floor, angle)
        {
            self.apply_chart(source, EditTransition::Edit { jump: Some(floor + 1) }, cx);
        }
    }

    fn edit_direction(&mut self, angle: u16, cx: &mut Context<Self>) {
        if self.job.is_some() || self.playtest {
            return;
        }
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
                    Ok(geometry) => {
                        let mut chart = Chart::from_source(source, path, geometry);
                        chart.title = editor.project_meta.display_title(&chart.title).to_owned();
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
                        editor.sync_chart_data_editor(false, cx);
                        let duration = editor.duration();
                        editor.wave_view.clamp(duration);
                        editor.sync_dirty();
                        editor.saved = None;
                        editor.clear_message();
                        editor.replace_preview_chart(None, cx);
                        editor.sync_tile_inspector(cx);
                        let max_floor = editor.chart.as_ref().unwrap().steps.len();
                        if let Some((primary, floors)) = editor.pending_selection.take() {
                            editor.selected = primary.min(max_floor);
                            editor.selected_floors =
                                floors.into_iter().map(|f| f.min(max_floor)).collect();
                            editor.selection_anchor = Some(editor.selected);
                            editor.time = editor.time.min(editor.duration());
                            if !editor.playing {
                                editor.show_wheel = editor.selected_floors.len() == 1;
                            } else {
                                editor.show_wheel = false;
                            }
                        } else {
                            match transition {
                                EditTransition::Edit { jump: Some(floor) } => {
                                    let chart = editor.chart.as_ref().unwrap();
                                    editor.selected = floor.min(max_floor);
                                    editor.selected_floors = BTreeSet::from([editor.selected]);
                                    editor.selection_anchor = Some(editor.selected);
                                    editor.camera.center = chart.tile_location(editor.selected).0;
                                    editor.time = editor.time.min(editor.duration());
                                    editor.show_wheel = true;
                                }
                                EditTransition::Edit { jump: None } => {
                                    editor.selected = editor.selected.min(max_floor);
                                    editor.selected_floors.retain(|&f| f <= max_floor);
                                    editor.time = editor.time.min(editor.duration());
                                }
                                EditTransition::Undo | EditTransition::Redo => {
                                    let chart = editor.chart.as_ref().unwrap();
                                    let target = restored.unwrap_or(editor.selected);
                                    editor.selected = target.min(max_floor);
                                    editor.selected_floors.retain(|&f| f <= max_floor);
                                    editor.time = editor.time.min(editor.duration());
                                    if !editor.playing {
                                        editor.camera.center =
                                            chart.tile_location(editor.selected).0;
                                    } else {
                                        editor.sync_audio();
                                    }
                                }
                            }
                        }
                        editor.sync_tile_inspector(cx);
                    }
                    Err(error) => editor.set_error(error),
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
        if let Some(modal) = &self.build_modal {
            match modal.phase {
                build_modal::BuildPhase::Configure => {
                    if !modifiers.modified() {
                        match key {
                            "escape" => {
                                self.close_build_modal(window, cx);
                                window.prevent_default();
                                cx.stop_propagation();
                            }
                            "enter" if self.can_submit_build(cx) => {
                                self.start_game_build(cx);
                                window.prevent_default();
                                cx.stop_propagation();
                            }
                            _ => (),
                        }
                    }
                }
                build_modal::BuildPhase::Running => {}
                build_modal::BuildPhase::Succeeded(_) | build_modal::BuildPhase::Failed { .. } => {
                    if !modifiers.modified() && key == "escape" {
                        self.close_build_modal(window, cx);
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                }
            }
            return;
        }
        if self.metadata_form.is_some() {
            let add_world_open = self
                .metadata_form
                .as_ref()
                .is_some_and(|form| form.add_world_dialog.is_some());
            if add_world_open {
                if key == "tab" && !modifiers.control && !modifiers.platform && !modifiers.alt {
                    if let Some(dialog) = self
                        .metadata_form
                        .as_ref()
                        .and_then(|form| form.add_world_dialog.as_ref())
                        && !dialog.is_composing(cx)
                    {
                        dialog.cycle_focus(modifiers.shift, window, cx);
                        window.prevent_default();
                        cx.stop_propagation();
                        cx.notify();
                    }
                } else if !modifiers.modified() {
                    let composing = self
                        .metadata_form
                        .as_ref()
                        .and_then(|form| form.add_world_dialog.as_ref())
                        .is_some_and(|dialog| dialog.is_composing(cx));
                    match key {
                        "escape" => {
                            self.close_add_world_dialog(window, cx);
                            window.prevent_default();
                            cx.stop_propagation();
                        }
                        "enter" if !composing => {
                            self.commit_add_world_dialog(window, cx);
                            window.prevent_default();
                            cx.stop_propagation();
                        }
                        _ => (),
                    }
                }
                return;
            }
            if key == "tab" && !modifiers.control && !modifiers.platform && !modifiers.alt {
                if let Some(form) = self.metadata_form.as_ref()
                    && !form.is_composing(cx)
                {
                    form.cycle_focus(modifiers.shift, window, cx);
                    window.prevent_default();
                    cx.stop_propagation();
                    cx.notify();
                }
            } else if !modifiers.modified() {
                match key {
                    "escape" => {
                        if let Some(form) = self.metadata_form.as_mut()
                            && (form.world_dropdown_open || form.beat_sound_menu_open)
                        {
                            form.world_dropdown_open = false;
                            form.beat_sound_menu_open = false;
                            cx.notify();
                        } else {
                            self.close_metadata_modal(window, cx);
                        }
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                    "enter" => {
                        self.commit_metadata_modal(window, cx);
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                    _ => (),
                }
            }
            return;
        }
        if self.recent_menu_open {
            if modifiers.control && !modifiers.platform && !modifiers.alt && !modifiers.shift {
                match key {
                    "n" if !event.is_held => {
                        self.file_action(FileAction::New, window, cx);
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                    "o" if !event.is_held => {
                        self.file_action(FileAction::Open(None), window, cx);
                        window.prevent_default();
                        cx.stop_propagation();
                    }
                    _ => (),
                }
            } else if !modifiers.modified() && key == "escape" {
                self.close_recent_menu(cx);
                window.prevent_default();
                cx.stop_propagation();
            }
            return;
        }
        if self.bookmark_menu.is_some() {
            if !modifiers.modified() && key == "escape" {
                self.close_bookmark_menu(cx);
            }
            window.prevent_default();
            cx.stop_propagation();
            return;
        }
        if !modifiers.modified() && key == "escape" && self.track_menu.take().is_some() {
            window.prevent_default();
            cx.stop_propagation();
            cx.notify();
            return;
        }
        if !modifiers.modified() && key == "escape" && self.close_tile_inspector_popups(cx) {
            window.prevent_default();
            cx.stop_propagation();
            return;
        }
        if self.is_code_editor_focused(window, cx) || self.is_tile_inspector_focused(window, cx) {
            if modifiers.control && !modifiers.platform && !modifiers.alt {
                match key {
                    "n" if !event.is_held && !modifiers.shift => {
                        self.file_action(FileAction::New, window, cx)
                    }
                    "o" if !event.is_held && !modifiers.shift => {
                        self.file_action(FileAction::Open(None), window, cx)
                    }
                    "s" if !event.is_held && modifiers.shift => self.save_as(window, cx),
                    "s" if !event.is_held => self.save(window, cx),
                    "b" if !event.is_held && !modifiers.shift => self.open_build_modal(window, cx),
                    _ => return,
                }
                window.prevent_default();
                cx.stop_propagation();
            }
            return;
        }
        if modifiers.control && !modifiers.platform && !modifiers.alt {
            match key {
                "n" if !event.is_held && !modifiers.shift => {
                    self.file_action(FileAction::New, window, cx)
                }
                "o" if !event.is_held && !modifiers.shift => {
                    self.file_action(FileAction::Open(None), window, cx)
                }
                "s" if !event.is_held && modifiers.shift => self.save_as(window, cx),
                "s" if !event.is_held => self.save(window, cx),
                "b" if !event.is_held && !modifiers.shift => self.open_build_modal(window, cx),
                "z" if modifiers.shift => self.redo(cx),
                "z" => self.undo(cx),
                "y" if !modifiers.shift => self.redo(cx),
                "c" if !event.is_held && modifiers.shift && !self.playtest => {
                    self.copy_selected_tile_events(cx)
                }
                "c" if !event.is_held && !self.playtest => self.copy_selected_tiles(cx),
                "v" if !event.is_held && modifiers.shift && !self.playtest => {
                    self.paste_tile_events(cx)
                }
                "v" if !event.is_held && !self.playtest => self.paste_tiles_after(cx),
                "i" if !event.is_held && !modifiers.shift && !self.playtest => {
                    self.insert_tile_after(cx)
                }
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
                "p" if self.viewport_mode == ViewportMode::Chart => {
                    if !event.is_held && !modifiers.modified() && self.job.is_none() {
                        self.toggle_playtest(window, cx);
                    }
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
                    if self
                        .playtest_opening
                        .is_none_or(|(start, _)| self.time >= start)
                    {
                        self.preview.input(key, self.time, "Down");
                        self.audio.hit(self.project_meta.beat_sound, true);
                        cx.notify();
                    }
                }
                _ if self.playtest => return,
                "m" if !modifiers.modified() => {
                    if !event.is_held {
                        self.add_timeline_bookmark(cx);
                    }
                }
                "left" if !modifiers.modified() => self.step_beat(-1.0, cx),
                "right" if !modifiers.modified() => self.step_beat(1.0, cx),
                "up" if !modifiers.modified() => {
                    self.select_floor(self.selected.saturating_sub(1), cx);
                }
                "down" if !modifiers.modified() => {
                    self.select_floor(self.selected + 1, cx);
                }
                "+" | "=" if self.board_focus.is_focused(window) => self.zoom(true, cx),
                "-" if self.board_focus.is_focused(window) => self.zoom(false, cx),
                "f" if !modifiers.modified() => {
                    if !event.is_held {
                        self.select_current_floor(cx);
                    }
                }
                "n" if !modifiers.modified() => {
                    if !event.is_held {
                        self.toggle_tile_numbers(cx);
                    }
                }
                "v" if !modifiers.modified() => {
                    if !event.is_held {
                        self.toggle_preview_camera(cx);
                    }
                }
                "insert" if !modifiers.modified() => {
                    if !event.is_held {
                        self.insert_tile_after(cx);
                    }
                }
                "delete" | "backspace" if !modifiers.modified() => {
                    if !event.is_held {
                        self.delete_selected_tiles(cx);
                    }
                }
                _ => {
                    let Some(&(_, angle)) = DIRECTIONS
                        .iter()
                        .find(|(letter, _)| key.eq_ignore_ascii_case(&letter.to_string()))
                    else {
                        return;
                    };
                    if let Some(floor) = self.direction_wheel_floor() {
                        if !event.is_held {
                            self.insert_tile_in_direction(floor, angle, cx);
                        }
                    } else {
                        self.edit_direction(angle, cx);
                    }
                }
            }
        } else {
            return;
        }
        window.prevent_default();
        cx.stop_propagation();
    }

    fn key_up(&mut self, event: &KeyUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.has_blocking_overlay() || self.viewport_mode != ViewportMode::Chart {
            return;
        }
        if self.playtest
            && self.playing
            && self.speed > 0
            && self
                .playtest_opening
                .is_none_or(|(start, _)| self.time >= start)
            && !matches!(event.keystroke.key.as_str(), "space" | "home" | "end" | "p")
        {
            self.preview.input(&event.keystroke.key, self.time, "Up");
            cx.notify();
        }
    }

    fn zoom(&mut self, inward: bool, cx: &mut Context<Self>) {
        if self.playtest || self.preview_camera {
            return;
        }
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
        if self.has_blocking_overlay() {
            let cleared = self.drag.take().is_some() | self.wave_hover.take().is_some();
            if cleared {
                cx.notify();
            }
            return;
        }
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
        let expected_button = match &self.drag {
            Some(Drag::Pan { .. }) => Some(MouseButton::Right),
            Some(
                Drag::BoxSelect { .. }
                | Drag::Scrub(_)
                | Drag::Bookmark(_)
                | Drag::ParamScrub { .. }
                | Drag::Resize { .. },
            ) => Some(MouseButton::Left),
            None => None,
        };
        if expected_button.is_some() && event.pressed_button != expected_button {
            match self.drag.take() {
                Some(Drag::Scrub(_)) => {
                    self.sync_audio();
                    cx.notify();
                }
                Some(Drag::ParamScrub {
                    key, moved: true, ..
                }) => {
                    self.finish_param_scrub(key, cx);
                }
                Some(
                    Drag::Resize { .. }
                    | Drag::BoxSelect { .. }
                    | Drag::Pan { .. }
                    | Drag::Bookmark(_)
                    | Drag::ParamScrub { .. },
                ) => cx.notify(),
                None => (),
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
                if *moved && !self.playtest {
                    let delta = event.position - *last;
                    *last = event.position;
                    self.sync_free_camera();
                    self.camera.center[0] -= f32::from(delta.x) / self.camera.scale;
                    self.camera.center[1] -= f32::from(delta.y) / self.camera.scale;
                    cx.notify();
                }
            }
            Some(Drag::BoxSelect {
                origin,
                current,
                moved,
                ..
            }) => {
                *current = event.position;
                let offset = event.position - *origin;
                let moved_now = offset.x.abs() + offset.y.abs() > px(4.0);
                *moved |= moved_now;
                if *moved {
                    cx.notify();
                }
            }
            Some(Drag::Scrub(surface)) => {
                let surface = *surface;
                self.scrub(surface, event.position, cx);
            }
            Some(Drag::Bookmark(drag)) => {
                let drag = *drag;
                self.move_timeline_bookmark(drag, event.position.x, cx);
            }
            Some(Drag::ParamScrub {
                key,
                origin,
                initial,
                step,
                px_per_step,
                integer,
                moved,
            }) => {
                let delta_x = f32::from(event.position.x - origin.x);
                if !*moved && delta_x.abs() > 3.0 {
                    *moved = true;
                }
                if *moved {
                    let (key, initial, step, px_per_step, integer) =
                        (*key, *initial, *step, *px_per_step, *integer);
                    self.update_param_scrub(
                        key,
                        initial,
                        step,
                        px_per_step,
                        integer,
                        delta_x,
                        event.modifiers.shift,
                        window,
                        cx,
                    );
                    cx.notify();
                }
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
        if self.has_blocking_overlay() {
            if self.drag.take().is_some() {
                cx.notify();
            }
            return;
        }
        match self.drag.take() {
            Some(Drag::BoxSelect {
                origin,
                current,
                moved,
                additive,
                range,
            }) if event.button == MouseButton::Left && !self.playtest => {
                let bounds = self.areas[Surface::Board as usize].get();
                if moved {
                    let rect = normalized_rect(origin, current);
                    let picked = self
                        .preview
                        .camera
                        .filter(|view| view.zoom > 0.0)
                        .map(|view| board::pick_in_rect(&self.preview.tiles, bounds, view, rect))
                        .unwrap_or_default();
                    if !additive {
                        self.selected_floors.clear();
                    }
                    for floor in &picked {
                        self.selected_floors.insert(*floor);
                    }
                    if let Some(&first) = picked.first() {
                        self.selected = first;
                        self.selection_anchor = Some(first);
                        self.sync_tile_inspector(cx);
                    }
                    if !self.playing && self.selected_floors.len() == 1 {
                        self.show_wheel = true;
                    } else {
                        self.show_wheel = false;
                    }
                } else {
                    let picked = self.pick_tile_at(bounds, event.position);
                    if let Some(floor) = picked {
                        if range {
                            let anchor = self.selection_anchor.unwrap_or(self.selected);
                            let (lo, hi) = if anchor <= floor {
                                (anchor, floor)
                            } else {
                                (floor, anchor)
                            };
                            if !additive {
                                self.selected_floors.clear();
                            }
                            for f in lo..=hi {
                                self.selected_floors.insert(f);
                            }
                            self.selected = floor;
                        } else if additive {
                            if self.selected_floors.contains(&floor) {
                                self.selected_floors.remove(&floor);
                                if self.selected == floor
                                    && let Some(&fallback) = self.selected_floors.iter().next_back()
                                {
                                    self.selected = fallback;
                                }
                            } else {
                                self.selected_floors.insert(floor);
                                self.selected = floor;
                                self.selection_anchor = Some(floor);
                            }
                        } else {
                            self.selected_floors.clear();
                            self.selected_floors.insert(floor);
                            self.selected = floor;
                            self.selection_anchor = Some(floor);
                        }
                        self.sync_tile_inspector(cx);
                        if !self.playing && self.selected_floors.len() == 1 {
                            self.show_wheel = true;
                        } else {
                            self.show_wheel = false;
                        }
                    } else if !additive {
                        self.selected_floors.clear();
                        self.show_wheel = false;
                    }
                }
            }
            Some(Drag::Pan { moved: false, .. })
                if event.button == MouseButton::Right && !self.playtest =>
            {
                let bounds = self.areas[Surface::Board as usize].get();
                if let Some(floor) = self.pick_tile_at(bounds, event.position) {
                    if !self.selected_floors.contains(&floor) {
                        self.selected_floors.clear();
                        self.selected_floors.insert(floor);
                        self.selected = floor;
                        self.selection_anchor = Some(floor);
                        self.sync_tile_inspector(cx);
                    }
                    self.show_wheel = false;
                    self.track_menu = Some(TrackContextMenu {
                        position: event.position,
                        target_floor: floor,
                    });
                } else {
                    self.track_menu = None;
                }
            }
            Some(Drag::Scrub(surface)) if event.button == MouseButton::Left => {
                self.scrub(surface, event.position, cx);
                self.sync_audio();
            }
            Some(Drag::Bookmark(drag)) if event.button == MouseButton::Left => {
                self.finish_timeline_bookmark(drag, event.position.x);
            }
            Some(Drag::ParamScrub { key, moved, .. }) if event.button == MouseButton::Left => {
                if moved {
                    self.finish_param_scrub(key, cx);
                }
            }
            Some(other) => {
                // 其他按键抬起时，若不是匹配当前拖拽类型的按键，恢复拖拽状态
                let mismatched = matches!(
                    (&other, event.button),
                    (Drag::BoxSelect { .. }, MouseButton::Right)
                        | (Drag::Pan { .. }, MouseButton::Left)
                        | (Drag::Scrub(_) | Drag::Bookmark(_), MouseButton::Right)
                        | (Drag::ParamScrub { .. }, MouseButton::Right)
                        | (Drag::Resize { .. }, MouseButton::Right)
                );
                if mismatched {
                    self.drag = Some(other);
                    return;
                }
            }
            None => return,
        }
        cx.notify();
    }
}

fn normalized_rect(a: Point<Pixels>, b: Point<Pixels>) -> Bounds<Pixels> {
    let left = a.x.min(b.x);
    let top = a.y.min(b.y);
    let right = a.x.max(b.x);
    let bottom = a.y.max(b.y);
    Bounds::new(point(left, top), size(right - left, bottom - top))
}

fn load_tracks_for_audio(song: PathBuf) -> (Vec<Track>, Option<String>, Option<PathBuf>) {
    if let Some(stems) = crate::stems::load_cached(&song) {
        (stems, None, None)
    } else {
        match Track::read(song.clone()) {
            Ok(track) => (vec![track], None, Some(song)),
            Err(error) => (Vec::new(), Some(format!("音频载入失败 · {error}")), None),
        }
    }
}

fn load_external_song(
    song_candidate: Option<PathBuf>,
    metadata: &mut ProjectMetadata,
) -> (
    Option<EmbeddedAudio>,
    Vec<Track>,
    Option<String>,
    Option<PathBuf>,
) {
    let Some(song_path) = song_candidate else {
        return (None, Vec::new(), None, None);
    };
    let embedded = match EmbeddedAudio::from_file(&song_path) {
        Ok(audio) => {
            metadata.audio = Some(audio.meta.clone());
            Some(audio)
        }
        Err(error) => {
            return (
                None,
                Vec::new(),
                Some(format!("读取原曲音频失败 · {error}")),
                None,
            );
        }
    };
    let (tracks, warning, auto_separate) = load_tracks_for_audio(song_path);
    (embedded, tracks, warning, auto_separate)
}

fn default_save_filename(
    current_path: Option<&Path>,
    suggested_stem: Option<&str>,
    meta_title: &str,
) -> String {
    if let Some(path) = current_path
        && chart::is_adrb_project(path)
        && let Some(name) = path.file_name().and_then(|name| name.to_str())
    {
        return name.to_owned();
    }
    let stem = suggested_stem
        .filter(|stem| !stem.trim().is_empty())
        .or_else(|| {
            current_path
                .and_then(Path::file_stem)
                .and_then(|stem| stem.to_str())
                .filter(|stem| !stem.trim().is_empty())
        })
        .or_else(|| {
            let trimmed = meta_title.trim();
            (!trimmed.is_empty()).then_some(trimmed)
        })
        .unwrap_or("untitled");
    let clean: String = stem
        .chars()
        .map(|ch| {
            if matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                ch
            }
        })
        .collect();
    let clean = clean.trim().trim_end_matches('.');
    let clean = if clean.is_empty() { "untitled" } else { clean };
    format!("{clean}.adrb")
}

fn ensure_project_extension(path: PathBuf) -> PathBuf {
    if chart::is_adrb_project(&path) {
        path
    } else if path.extension().is_none() {
        path.with_extension("adrb")
    } else {
        let mut name = path.into_os_string();
        name.push(".adrb");
        PathBuf::from(name)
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

fn read_recent_title(path: &Path) -> Option<String> {
    chart::is_adrb_project(path)
        .then(|| AdrbProject::read_metadata(path).ok())
        .flatten()
        .map(|meta| meta.title.trim().to_owned())
        .filter(|title| !title.is_empty())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use gpui::{point, px, size};

    use super::{PanelSizes, Split, ensure_project_extension};

    #[test]
    fn ensures_adrb_extension_for_all_saved_paths() {
        assert_eq!(
            ensure_project_extension(PathBuf::from("demo.adrb")),
            PathBuf::from("demo.adrb")
        );
        assert_eq!(
            ensure_project_extension(PathBuf::from("demo.ADRB")),
            PathBuf::from("demo.ADRB")
        );
        assert_eq!(
            ensure_project_extension(PathBuf::from("demo")),
            PathBuf::from("demo.adrb")
        );
        assert_eq!(
            ensure_project_extension(PathBuf::from("demo.py")),
            PathBuf::from("demo.py.adrb")
        );
    }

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
