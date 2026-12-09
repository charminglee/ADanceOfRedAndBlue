use std::{
    collections::BTreeSet,
    f32::consts::{FRAC_PI_2, TAU},
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

use gpui::{
    App, Bounds, ClipboardItem, Context, Div, Entity, FontWeight, Hsla, KeyDownEvent, MouseButton,
    PathBuilder, Pixels, Point, ScrollHandle, SharedString, Stateful, Transformation, Window, canvas,
    deferred, div, point, prelude::*, px, radians, rgb, size,
};

use super::{
    Editor, ShaderCompileStatus, ViewportMode,
    metadata_modal::{AddWorldDialog, format_bytes, render_add_world_dialog_overlay},
    text_field::TextField,
    view::{ButtonStyle, button},
};
use crate::{
    builder::{
        ArtifactDetail, ArtifactStatus, BuildArtifact, BuildEvent, BuildMetricKey, BuildRequest,
        BuildStage, BuildSummary, DiffLineKind, LogKind, RepoBuildContext, inspect_repo_for_project,
        is_valid_identifier, run_build, suggest_song_id,
    },
    preview::shader::find_background_entry,
    resources::locate_repository_root,
    theme::{self, icon, path, rect, scaled, tone, ui},
};

const BG_PANEL: u32 = 0x101013;
const SURFACE_DARK: u32 = 0x0b0b0e;
const CMD_BG: u32 = 0x141419;
const NODE_IDLE_BG: u32 = 0x141418;
const NODE_ACTIVE_BG: u32 = 0x112035;
const NODE_DONE_BG: u32 = 0x0f241c;
const NODE_ERR_BG: u32 = 0x2a1216;
const BORDER_SOFT: u32 = 0x222227;
const MUTED_DIM: u32 = 0x6f6f76;
const MAX_LOGS: usize = 500;

pub(super) struct BuildForm {
    pub song_id: Entity<TextField>,
    pub display_name: Entity<TextField>,
    pub selected_world_idx: usize,
    pub world_dropdown_open: bool,
    pub add_world_dialog: Option<AddWorldDialog>,
    pub cover_override: Option<PathBuf>,
    pub include_shader: bool,
    pub shader_bg_name: Entity<TextField>,
    pub rebuild_all_audio: bool,
}

impl BuildForm {
    pub fn is_composing(&self, cx: &App) -> bool {
        self.fields()
            .into_iter()
            .any(|field| field.read(cx).is_composing())
    }

    pub fn cycle_focus(&self, reverse: bool, window: &mut Window, cx: &App) {
        let fields = self.fields();
        let current = fields
            .iter()
            .position(|field| field.read(cx).focus_handle().is_focused(window));
        let next = match (current, reverse) {
            (Some(index), false) => (index + 1) % fields.len(),
            (Some(index), true) => (index + fields.len() - 1) % fields.len(),
            (None, false) => 0,
            (None, true) => fields.len() - 1,
        };
        window.focus(fields[next].read(cx).focus_handle());
    }

    fn fields(&self) -> Vec<&Entity<TextField>> {
        if self.include_shader {
            vec![&self.song_id, &self.display_name, &self.shader_bg_name]
        } else {
            vec![&self.song_id, &self.display_name]
        }
    }
}

#[derive(Clone)]
enum StageCellState {
    Pending,
    Active,
    Done {
        elapsed: Duration,
        summary: SharedString,
    },
    Failed,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ResultTab {
    Artifacts,
    Logs,
}

#[derive(Clone)]
struct BuildLogLine {
    kind: LogKind,
    text: SharedString,
}

pub(super) enum BuildPhase {
    Configure,
    Running,
    Succeeded(BuildSummary),
    Failed {
        stage: BuildStage,
        error: SharedString,
    },
}

pub(super) struct BuildModal {
    pub context: RepoBuildContext,
    pub form: BuildForm,
    pub phase: BuildPhase,
    pub started_at: Instant,
    pub elapsed_frozen: Option<Duration>,
    stage_states: [StageCellState; 6],
    active_stage: BuildStage,
    headline: SharedString,
    current_detail: SharedString,
    target_progress: f32,
    display_progress: f32,
    metrics: [Option<SharedString>; 4],
    logs: Vec<BuildLogLine>,
    log_expanded: bool,
    log_scroll: ScrollHandle,
    result_tab: ResultTab,
    expanded_artifacts: BTreeSet<String>,
    artifact_scroll: ScrollHandle,
    copied_at: Option<Instant>,
    orb_angle: f32,
    merge_t: f32,
    pulse_t: f32,
    scan_t: f32,
    last_anim: Option<Instant>,
    shockwaves: Vec<(f32, f32, u32)>,
}

impl BuildModal {
    fn new(context: RepoBuildContext, form: BuildForm) -> Self {
        Self {
            context,
            form,
            phase: BuildPhase::Configure,
            started_at: Instant::now(),
            elapsed_frozen: None,
            stage_states: std::array::from_fn(|_| StageCellState::Pending),
            active_stage: BuildStage::InstallProject,
            headline: "准备构建游戏资源".into(),
            current_detail: "等待开始…".into(),
            target_progress: 0.0,
            display_progress: 0.0,
            metrics: std::array::from_fn(|_| None),
            logs: Vec::new(),
            log_expanded: false,
            log_scroll: ScrollHandle::new(),
            result_tab: ResultTab::Logs,
            expanded_artifacts: BTreeSet::new(),
            artifact_scroll: ScrollHandle::new(),
            copied_at: None,
            orb_angle: 0.0,
            merge_t: 0.0,
            pulse_t: 0.0,
            scan_t: 0.0,
            last_anim: None,
            shockwaves: Vec::new(),
        }
    }

    fn reset_for_run(&mut self) {
        self.phase = BuildPhase::Running;
        self.started_at = Instant::now();
        self.elapsed_frozen = None;
        self.stage_states = std::array::from_fn(|_| StageCellState::Pending);
        self.active_stage = BuildStage::InstallProject;
        self.headline = "正在初始化构建管线".into();
        self.current_detail = "创建隔离暂存区…".into();
        self.target_progress = 2.0;
        self.display_progress = 0.0;
        self.metrics = std::array::from_fn(|_| None);
        self.logs.clear();
        self.log_expanded = false;
        self.result_tab = ResultTab::Logs;
        self.expanded_artifacts.clear();
        self.copied_at = None;
        self.merge_t = 0.0;
        self.last_anim = Some(Instant::now());
        self.shockwaves = vec![(0.24, 0.72, theme::ORB_BLUE)];
    }

    fn push_log(&mut self, kind: LogKind, text: impl Into<SharedString>) {
        if self.logs.len() >= MAX_LOGS {
            self.logs.remove(0);
        }
        self.logs.push(BuildLogLine {
            kind,
            text: text.into(),
        });
        self.log_scroll.scroll_to_bottom();
    }

    fn apply_event(&mut self, event: BuildEvent) {
        match event {
            BuildEvent::StageStart {
                stage,
                headline,
                detail,
                progress,
            } => {
                if stage != self.active_stage {
                    self.shockwaves.push((
                        0.22,
                        0.75,
                        if stage.index() % 2 == 1 {
                            theme::ORB_RED
                        } else {
                            theme::ORB_BLUE
                        },
                    ));
                }
                self.active_stage = stage;
                self.stage_states[stage.index()] = StageCellState::Active;
                self.headline = headline.into();
                self.current_detail = detail.into();
                self.target_progress = self.target_progress.max(progress.clamp(0.0, 99.0));
            }
            BuildEvent::StageProgress {
                stage,
                detail,
                progress,
            } => {
                self.active_stage = stage;
                self.current_detail = detail.into();
                self.target_progress = self.target_progress.max(progress.clamp(0.0, 99.0));
            }
            BuildEvent::StageDone {
                stage,
                elapsed,
                summary,
            } => {
                self.stage_states[stage.index()] = StageCellState::Done {
                    elapsed,
                    summary: summary.into(),
                };
            }
            BuildEvent::Log { kind, text } => {
                self.push_log(kind, text);
            }
            BuildEvent::Metric { key, value } => {
                self.metrics[key as usize] = Some(value.into());
            }
            BuildEvent::Finished(summary) => {
                self.elapsed_frozen = Some(summary.total_elapsed);
                self.target_progress = 100.0;
                self.headline = "构建完成，当前谱面已完整实装到游戏".into();
                self.current_detail = format!(
                    "写入 {} 文件 · 耗时 {:.2}s",
                    summary.written_files,
                    summary.total_elapsed.as_secs_f32()
                )
                .into();
                self.shockwaves.push((0.20, 0.88, theme::GREEN));
                self.shockwaves.push((0.14, 0.65, theme::ORB_BLUE));
                self.result_tab = ResultTab::Artifacts;
                self.phase = BuildPhase::Succeeded(summary);
            }
            BuildEvent::Failed { stage, error } => {
                self.elapsed_frozen = Some(self.started_at.elapsed());
                self.stage_states[stage.index()] = StageCellState::Failed;
                self.headline = format!("构建中止：{}阶段未通过", stage.title()).into();
                self.current_detail = error.clone().into();
                self.push_log(LogKind::Err, format!("[error] {error}"));
                self.log_expanded = true;
                self.shockwaves.push((0.22, 0.80, theme::ERROR));
                self.phase = BuildPhase::Failed {
                    stage,
                    error: error.into(),
                };
            }
        }
    }

    fn elapsed(&self) -> Duration {
        self.elapsed_frozen
            .unwrap_or_else(|| self.started_at.elapsed())
    }

    fn all_logs_text(&self) -> String {
        let mut out = String::new();
        for line in &self.logs {
            out.push_str(line.text.as_ref());
            out.push('\n');
        }
        out
    }

    fn needs_animation(&self) -> bool {
        match self.phase {
            BuildPhase::Configure => false,
            BuildPhase::Running => true,
            BuildPhase::Succeeded(_) => {
                self.merge_t < 0.999
                    || (100.0 - self.display_progress).abs() > 0.1
                    || !self.shockwaves.is_empty()
                    || self.copied_at.is_some()
            }
            BuildPhase::Failed { .. } => {
                !self.shockwaves.is_empty() || self.copied_at.is_some()
            }
        }
    }
}

struct FormValidation {
    song_id: String,
    display_name: String,
    shader_bg_name: String,
    world_id: String,
    is_update: bool,
    has_audio: bool,
    audio_note: String,
    has_cover: bool,
    cover_note: String,
    shader_note: String,
    error: Option<String>,
}

impl Editor {
    pub(super) fn is_build_running(&self) -> bool {
        self.build_modal
            .as_ref()
            .is_some_and(|m| matches!(m.phase, BuildPhase::Running))
    }

    pub(super) fn can_submit_build(&self, cx: &App) -> bool {
        let Some(modal) = &self.build_modal else {
            return false;
        };
        matches!(modal.phase, BuildPhase::Configure) && self.validate_build_form(modal, cx).error.is_none()
    }

    pub(super) fn open_build_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.chart.is_none()
            || self.job.is_some()
            || self.is_reloading()
            || self.build_modal.is_some()
        {
            return;
        }
        if self.viewport_mode == ViewportMode::ChartData && self.chart_data_dirty {
            self.apply_chart_data_now(cx);
        } else if self.viewport_mode == ViewportMode::Shader && self.shader_compile_pending {
            self.compile_shader_now(cx);
        }

        self.pause();
        self.drag = None;
        self.wave_hover = None;
        self.show_wheel = false;
        self.recent_menu_open = false;
        self.metadata_form = None;

        let Some(repo_root) = locate_repository_root() else {
            self.set_error("未检测到游戏模组仓库根目录，无法执行实装构建");
            cx.notify();
            return;
        };
        let context = match inspect_repo_for_project(&repo_root) {
            Ok(ctx) => ctx,
            Err(error) => {
                self.set_error(format!("读取游戏模组配置失败 · {error}"));
                cx.notify();
                return;
            }
        };
        if context.worlds.is_empty() {
            self.set_error("worlds.py 未配置任何世界，无法登记曲目");
            cx.notify();
            return;
        }
        self.available_worlds = context.worlds.clone();

        let chart = self.chart.as_ref().unwrap();
        let display_name = self.project_meta.display_title(&chart.title).trim().to_owned();
        let raw_stem = chart
            .path
            .as_deref()
            .and_then(|p| p.file_stem())
            .and_then(|s| s.to_str())
            .or_else(|| self.suggested_save_stem.as_deref())
            .unwrap_or(&display_name);
        let default_song_id = if is_valid_identifier(raw_stem) {
            raw_stem.to_owned()
        } else {
            suggest_song_id(raw_stem)
        };
        let module_path = format!("adrb_scripts.lib.charts.{default_song_id}");

        let meta_world = self.project_meta.world.trim();
        let selected_world_idx = (!meta_world.is_empty())
            .then(|| context.worlds.iter().position(|w| w.id == meta_world))
            .flatten()
            .or_else(|| context.world_index_for_module(&module_path))
            .unwrap_or_else(|| context.worlds.len().saturating_sub(1));

        let shader_text = self.shader_editor.read(cx).text().to_owned();
        let has_shader = !shader_text.trim().is_empty();
        let default_bg_name = context
            .existing_backgrounds
            .get(&module_path)
            .map(|(name, _)| name.clone())
            .or_else(|| {
                find_background_entry(&shader_text).and_then(|entry| {
                    entry
                        .display_name()
                        .strip_prefix("drawBackground_")
                        .filter(|s| is_valid_identifier(s))
                        .map(str::to_owned)
                })
            })
            .unwrap_or_else(|| default_song_id.clone());

        let song_id_field = cx.new(|cx| TextField::new(default_song_id, "小写字母/数字/下划线，如 neon_lights", cx));
        let display_name_field = cx.new(|cx| TextField::new(display_name, "选曲界面显示的曲名", cx));
        let shader_bg_field = cx.new(|cx| TextField::new(default_bg_name, "adrb_bg_<标识>.h 的英文标识", cx));
        window.focus(song_id_field.read(cx).focus_handle());

        let form = BuildForm {
            song_id: song_id_field,
            display_name: display_name_field,
            selected_world_idx,
            world_dropdown_open: false,
            add_world_dialog: None,
            cover_override: None,
            include_shader: has_shader,
            shader_bg_name: shader_bg_field,
            rebuild_all_audio: false,
        };
        self.build_modal = Some(BuildModal::new(context, form));
        cx.notify();
    }

    pub(super) fn close_build_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_build_running() {
            return;
        }
        if self.build_modal.take().is_some() {
            self.focus_active_viewport(window, cx);
            cx.notify();
        }
    }

    pub(super) fn pick_build_cover(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(modal) = &self.build_modal else {
            return;
        };
        if !matches!(modal.phase, BuildPhase::Configure) {
            return;
        }
        let picker = cx.prompt_for_paths(super::picker_options("选择选曲封面图片（.png）"));
        let editor = cx.weak_entity();
        window
            .spawn(cx, async move |cx| {
                if let Ok(Some(paths)) = super::picked_paths(picker.await.ok())
                    && let Some(path) = paths.into_iter().next()
                {
                    let _ = cx.update(|_, app| {
                        let _ = editor.update(app, |editor, cx| {
                            if let Some(modal) = &mut editor.build_modal {
                                modal.form.cover_override = Some(path);
                                cx.notify();
                            }
                        });
                    });
                }
            })
            .detach();
    }

    pub(super) fn start_game_build(&mut self, cx: &mut Context<Self>) {
        let Some(chart) = &self.chart else {
            return;
        };
        let Some(modal) = &self.build_modal else {
            return;
        };
        if matches!(modal.phase, BuildPhase::Running) {
            return;
        }
        let validation = self.validate_build_form(modal, cx);
        if let Some(err) = validation.error {
            self.set_error(err);
            cx.notify();
            return;
        }

        let target_world_id = validation.world_id.clone();
        let shader_text = self.shader_editor.read(cx).text().to_owned();
        let request = BuildRequest {
            repo_root: modal.context.repo_root.clone(),
            song_id: validation.song_id,
            display_name: validation.display_name,
            world_id: validation.world_id,
            chart_source: chart.source.clone(),
            artist: self.project_meta.artist.clone(),
            embedded_audio: self.project_audio.clone(),
            embedded_cover: self.project_cover.clone(),
            cover_source: modal.form.cover_override.clone(),
            custom_shader: (!shader_text.trim().is_empty()).then_some(shader_text),
            include_shader: modal.form.include_shader,
            shader_bg_name: validation.shader_bg_name,
            rebuild_all_audio: modal.form.rebuild_all_audio,
        };

        if let Some(modal) = &mut self.build_modal {
            modal.form.world_dropdown_open = false;
            modal.form.add_world_dialog = None;
            modal.reset_for_run();
        }
        self.clear_message();

        let (tx, rx) = async_channel::unbounded();
        thread::spawn(move || {
            let _ = run_build(request, |event| {
                let _ = tx.send_blocking(event);
            });
        });

        cx.spawn(async move |editor, cx| {
            while let Ok(event) = rx.recv().await {
                let keep_going = editor
                    .update(cx, |editor, cx| {
                        let finished = matches!(event, BuildEvent::Finished(_));
                        let Some(modal) = &mut editor.build_modal else {
                            return false;
                        };
                        modal.apply_event(event);
                        if finished {
                            editor.available_worlds = crate::builder::load_available_worlds();
                            if editor.project_meta.world != target_world_id {
                                editor.project_meta.world = target_world_id.clone();
                                editor.project_meta.touch();
                                editor.project_dirty = true;
                                editor.sync_dirty();
                                editor.saved = None;
                            }
                        }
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

        cx.notify();
    }

    pub(super) fn advance_build_modal(&mut self, window: &mut Window) {
        let Some(modal) = &mut self.build_modal else {
            return;
        };
        if let Some(copied_at) = modal.copied_at
            && copied_at.elapsed() >= Duration::from_millis(1400)
        {
            modal.copied_at = None;
        }
        if !modal.needs_animation() {
            modal.last_anim = None;
            return;
        }

        let now = Instant::now();
        let dt = modal
            .last_anim
            .replace(now)
            .map_or(0.0, |prev| (now - prev).as_secs_f32())
            .min(0.1);

        modal.scan_t = (modal.scan_t + dt / 2.4) % 1.0;
        modal.pulse_t = (modal.pulse_t + dt * 3.8) % TAU;

        let base_speed = match modal.phase {
            BuildPhase::Running => 1.75,
            BuildPhase::Succeeded(_) => 3.4,
            BuildPhase::Failed { .. } => 0.2,
            BuildPhase::Configure => 0.0,
        };
        modal.orb_angle = (modal.orb_angle + dt * base_speed) % TAU;

        if matches!(modal.phase, BuildPhase::Succeeded(_)) {
            modal.merge_t = (modal.merge_t + dt * 1.6).min(1.0);
        } else {
            modal.merge_t = (modal.merge_t - dt * 2.5).max(0.0);
        }

        for sw in &mut modal.shockwaves {
            sw.0 += dt * 0.85;
            sw.1 -= dt * 0.95;
        }
        modal.shockwaves.retain(|sw| sw.1 > 0.0);

        let follow = 1.0 - (-10.0 * dt).exp();
        modal.display_progress += (modal.target_progress - modal.display_progress) * follow;

        window.request_animation_frame();
    }

    fn validate_build_form(&self, modal: &BuildModal, cx: &App) -> FormValidation {
        let song_id = modal.form.song_id.read(cx).text().trim().to_owned();
        let display_name = modal.form.display_name.read(cx).text().trim().to_owned();
        let shader_bg_name = modal.form.shader_bg_name.read(cx).text().trim().to_owned();
        let world_id = modal
            .context
            .worlds
            .get(modal.form.selected_world_idx)
            .map(|w| w.id.clone())
            .unwrap_or_default();

        let module_path = format!("adrb_scripts.lib.charts.{song_id}");
        let is_update = modal.context.is_module_registered(&module_path);

        let existing_song = modal.context.song_ogg_path_for_id(&song_id);
        let (has_audio, audio_note) = if let Some(audio) = &self.project_audio {
            let fmt = if audio.meta.format.is_empty() {
                "AUDIO".to_owned()
            } else {
                audio.meta.format.to_ascii_uppercase()
            };
            (
                true,
                if fmt == "OGG" {
                    format!("使用工程内嵌原曲（{}）直接写入", audio.meta.filename)
                } else {
                    format!("使用工程内嵌 {fmt}，构建时自动转码为 OGG")
                },
            )
        } else if existing_song.is_some() {
            (
                true,
                format!("复用仓库已有音源 assets/songs/{song_id}.ogg"),
            )
        } else {
            (
                false,
                format!("工程未嵌入音频且仓库缺少 assets/songs/{song_id}.ogg"),
            )
        };

        let existing_cover = modal.context.cover_path_for_name(&display_name);
        let (has_cover, cover_note) = if let Some(custom) = &modal.form.cover_override {
            let fname = custom
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("cover.png");
            (true, format!("已选择外部封面：{fname}"))
        } else if let Some(cover) = &self.project_cover {
            let dims = if cover.meta.width > 0 && cover.meta.height > 0 {
                format!(" · {}×{}", cover.meta.width, cover.meta.height)
            } else {
                String::new()
            };
            (
                true,
                format!("使用工程内嵌封面（{}{dims}）", cover.meta.filename),
            )
        } else if existing_cover.is_some() {
            (true, format!("已匹配封面 song_cover/{display_name}.png"))
        } else {
            (
                false,
                format!("缺少 song_cover/{display_name}.png，请点击右侧选择图片"),
            )
        };

        let shader_text = self.shader_editor.read(cx).text().to_owned();
        let has_shader_code = !shader_text.trim().is_empty();
        let mut error = None;

        if !is_valid_identifier(&song_id) {
            error = Some("曲目 ID 须以小写字母开头，仅含小写字母、数字和下划线".to_owned());
        } else if display_name.is_empty() {
            error = Some("显示曲名不能为空".to_owned());
        } else if display_name
            .chars()
            .any(|c| matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*'))
        {
            error = Some("显示曲名不可包含文件路径非法字符（< > : \" / \\ | ? *）".to_owned());
        } else if world_id.is_empty() {
            error = Some("请选择目标世界".to_owned());
        } else if !is_update && modal.context.total_registered_charts >= 15 {
            error = Some("游戏曲目槽位已达上限（15 首），仅支持覆盖已有曲目".to_owned());
        } else if !has_audio {
            error = Some(audio_note.clone());
        } else if !has_cover {
            error = Some(cover_note.clone());
        }

        let shader_note = if !has_shader_code {
            "当前工程未编写自定义背景着色器".to_owned()
        } else if modal.form.include_shader {
            if let ShaderCompileStatus::Error(err) = &self.shader_status {
                if error.is_none() {
                    error = Some(format!("自定义背景着色器存在编译错误：{err}"));
                }
                "着色器编译未通过，请先在着色器页修正".to_owned()
            } else if find_background_entry(&shader_text).is_none() {
                if error.is_none() {
                    error = Some("自定义背景着色器缺少 drawBackground_<名称> 入口函数".to_owned());
                }
                "未找到 drawBackground_<名称> 入口函数".to_owned()
            } else if !is_valid_identifier(&shader_bg_name) {
                if error.is_none() {
                    error = Some("背景着色器标识须以小写字母开头，只含小写字母、数字和下划线".to_owned());
                }
                "背景标识格式不合法".to_owned()
            } else {
                format!("将实装至 shaders/glsl/adrb_bg_{shader_bg_name}.h 并登记")
            }
        } else {
            "未勾选实装，保留默认或已有背景配置".to_owned()
        };

        FormValidation {
            song_id,
            display_name,
            shader_bg_name,
            world_id,
            is_update,
            has_audio,
            audio_note,
            has_cover,
            cover_note,
            shader_note,
            error,
        }
    }

    pub(super) fn build_modal_overlay(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let modal = self.build_modal.as_ref()?;
        if self.is_reloading() {
            return None;
        }

        let panel = match &modal.phase {
            BuildPhase::Configure => self.render_build_config_panel(modal, cx),
            BuildPhase::Running | BuildPhase::Succeeded(_) | BuildPhase::Failed { .. } => {
                self.render_build_progress_panel(modal, cx)
            }
        };

        let can_close_backdrop = matches!(modal.phase, BuildPhase::Configure);
        let add_world_dialog_overlay = if matches!(modal.phase, BuildPhase::Configure) {
            modal
                .form
                .add_world_dialog
                .as_ref()
                .map(|dialog| render_add_world_dialog_overlay(dialog, cx))
        } else {
            None
        };
        Some(
            div()
                .id("build-modal-backdrop")
                .absolute()
                .inset_0()
                .bg(tone(theme::CANVAS, 0.78))
                .flex()
                .items_center()
                .justify_center()
                .p(ui(16.0))
                .occlude()
                .capture_key_down(cx.listener(|editor, event: &KeyDownEvent, window, cx| {
                    let modifiers = event.keystroke.modifiers;
                    if event.keystroke.key == "tab"
                        && !modifiers.control
                        && !modifiers.platform
                        && !modifiers.alt
                        && let Some(modal) = editor.build_modal.as_ref()
                        && matches!(modal.phase, BuildPhase::Configure)
                    {
                        if let Some(dialog) = modal.form.add_world_dialog.as_ref() {
                            if !dialog.is_composing(cx) {
                                dialog.cycle_focus(modifiers.shift, window, cx);
                                window.prevent_default();
                                cx.stop_propagation();
                                cx.notify();
                            }
                        } else if !modal.form.is_composing(cx) {
                            modal.form.cycle_focus(modifiers.shift, window, cx);
                            window.prevent_default();
                            cx.stop_propagation();
                            cx.notify();
                        }
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |editor, _, window, cx| {
                        if can_close_backdrop {
                            editor.close_build_modal(window, cx);
                        }
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
                .on_scroll_wheel(|_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .child(panel)
                .when_some(add_world_dialog_overlay, |backdrop, dialog| {
                    backdrop.child(dialog)
                }),
        )
    }

    fn render_build_config_panel(&self, modal: &BuildModal, cx: &mut Context<Self>) -> Stateful<Div> {
        let validation = self.validate_build_form(modal, cx);
        let has_shader_code = !self.shader_editor.read(cx).text().trim().is_empty();
        let slot_badge = if validation.is_update {
            format!(
                "覆盖更新 · 曲库 {}/15",
                modal.context.total_registered_charts
            )
        } else {
            format!(
                "新增曲目 · 曲库 {}/15",
                modal.context.total_registered_charts + 1
            )
        };

        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .px(ui(18.0))
            .py(ui(13.0))
            .border_b_1()
            .border_color(rgb(theme::BORDER))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(ui(9.0))
                    .child(icon("build", 15.0, theme::BLUE_TEXT))
                    .child(
                        div()
                            .text_size(ui(14.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(theme::BRIGHT))
                            .child("构建并实装到游戏"),
                    )
                    .child(
                        div()
                            .px(ui(7.0))
                            .py(ui(1.5))
                            .rounded(ui(4.0))
                            .bg(tone(
                                if validation.is_update {
                                    theme::GREEN
                                } else {
                                    theme::BLUE
                                },
                                0.16,
                            ))
                            .font_family(theme::MONO)
                            .text_size(ui(10.5))
                            .text_color(rgb(if validation.is_update {
                                theme::GREEN
                            } else {
                                theme::BLUE_TEXT
                            }))
                            .child(slot_badge),
                    ),
            )
            .child(button(
                "build-modal-close",
                None,
                Some("close"),
                ButtonStyle::Flat,
                true,
                cx.listener(|editor, _, window, cx| editor.close_build_modal(window, cx)),
            ));

        // 世界选择器（悬浮下拉 + 添加世界按钮，与工程信息弹窗一致）
        let selected_world = modal.context.worlds.get(modal.form.selected_world_idx);
        let world_selected = selected_world.is_some();
        let world_label = selected_world
            .map(|w| w.name.clone())
            .unwrap_or_else(|| "选择放入的世界（读取自 worlds.py）".to_owned());
        let mut dropdown_wrap = div().relative().flex_1().min_w_0().child(
            div()
                .id("build-world-trigger")
                .flex()
                .items_center()
                .justify_between()
                .gap(ui(8.0))
                .h(ui(30.0))
                .w_full()
                .px(ui(9.0))
                .rounded(px(theme::RADIUS))
                .border_1()
                .border_color(rgb(if modal.form.world_dropdown_open {
                    theme::BLUE_TRACK
                } else {
                    theme::DIVIDER
                }))
                .bg(rgb(theme::CANVAS))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(theme::HOVER)))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(|editor, _, _, cx| {
                    if let Some(modal) = &mut editor.build_modal {
                        modal.form.world_dropdown_open = !modal.form.world_dropdown_open;
                        cx.notify();
                    }
                }))
                .child(
                    div()
                        .truncate()
                        .text_size(ui(12.5))
                        .text_color(rgb(if world_selected {
                            theme::BRIGHT
                        } else {
                            theme::MUTED
                        }))
                        .child(world_label),
                )
                .child(
                    icon(
                        "chevron-down",
                        11.5,
                        if modal.form.world_dropdown_open {
                            theme::BRIGHT
                        } else {
                            theme::MUTED
                        },
                    )
                    .when(modal.form.world_dropdown_open, |chevron| {
                        chevron.with_transformation(Transformation::rotate(radians(
                            std::f32::consts::PI,
                        )))
                    }),
                ),
        );

        if modal.form.world_dropdown_open {
            let mut list = div()
                .id("build-world-dropdown")
                .flex()
                .flex_col()
                .max_h(ui(168.0))
                .overflow_y_scroll()
                .p(ui(4.0))
                .gap(ui(2.0))
                .rounded(px(theme::RADIUS))
                .border_1()
                .border_color(rgb(theme::DIVIDER))
                .bg(rgb(theme::CARD))
                .shadow_lg()
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_scroll_wheel(|_, _, cx| cx.stop_propagation());

            if modal.context.worlds.is_empty() {
                list = list.child(
                    div()
                        .px(ui(8.0))
                        .py(ui(8.0))
                        .text_size(ui(11.5))
                        .text_color(rgb(theme::MUTED))
                        .child("未读取到 worlds.py 中的世界配置"),
                );
            } else {
                for (idx, world) in modal.context.worlds.iter().enumerate() {
                    let is_selected = idx == modal.form.selected_world_idx;
                    list = list.child(
                        div()
                            .id(("build-world-opt", idx))
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(ui(8.0))
                            .px(ui(8.0))
                            .py(ui(5.5))
                            .rounded(ui(4.0))
                            .cursor_pointer()
                            .when(is_selected, |item| item.bg(tone(theme::BLUE, 0.20)))
                            .hover(move |s| {
                                s.bg(if is_selected {
                                    tone(theme::BLUE, 0.28)
                                } else {
                                    rgb(theme::HOVER).into()
                                })
                            })
                            .on_click(cx.listener(move |editor, _, _, cx| {
                                if let Some(modal) = &mut editor.build_modal {
                                    modal.form.selected_world_idx = idx;
                                    modal.form.world_dropdown_open = false;
                                    cx.notify();
                                }
                            }))
                            .child(
                                div()
                                    .flex()
                                    .flex_1()
                                    .min_w_0()
                                    .items_center()
                                    .gap(ui(8.0))
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(ui(12.0))
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(rgb(if is_selected {
                                                theme::BRIGHT
                                            } else {
                                                theme::TEXT
                                            }))
                                            .child(world.name.clone()),
                                    )
                                    .child(
                                        div()
                                            .font_family(theme::MONO)
                                            .text_size(ui(10.0))
                                            .text_color(rgb(theme::MUTED))
                                            .child(format!("{} · {} 首", world.id, world.charts.len())),
                                    ),
                            )
                            .when(is_selected, |item| {
                                item.child(icon("check", 12.0, theme::BLUE_TEXT))
                            }),
                    );
                }
            }

            dropdown_wrap = dropdown_wrap.child(
                deferred(
                    div()
                        .absolute()
                        .top_full()
                        .left_0()
                        .right_0()
                        .mt(ui(4.0))
                        .child(list),
                )
                .with_priority(1),
            );
        }

        let world_selector_row = div()
            .flex()
            .items_center()
            .gap(ui(6.0))
            .child(dropdown_wrap)
            .child(
                button(
                    "build-world-add",
                    Some("添加"),
                    Some("plus"),
                    ButtonStyle::Outline,
                    true,
                    cx.listener(|editor, _, window, cx| editor.open_add_world_dialog(window, cx)),
                )
                .h(ui(30.0))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
            );

        // 封面行
        let cover_row = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(ui(10.0))
            .px(ui(10.0))
            .py(ui(8.0))
            .rounded(px(theme::RADIUS))
            .border_1()
            .border_color(if validation.has_cover {
                tone(theme::GREEN, 0.28)
            } else {
                tone(theme::ERROR, 0.35)
            })
            .bg(rgb(theme::CANVAS))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(ui(8.0))
                    .child(icon(
                        "image",
                        14.0,
                        if validation.has_cover {
                            theme::GREEN
                        } else {
                            theme::ERROR
                        },
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .flex_col()
                            .gap(ui(1.0))
                            .child(
                                div()
                                    .text_size(ui(12.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(theme::BRIGHT))
                                    .child("选曲封面 PNG"),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .font_family(theme::MONO)
                                    .text_size(ui(10.5))
                                    .text_color(rgb(if validation.has_cover {
                                        theme::MUTED
                                    } else {
                                        theme::ERROR
                                    }))
                                    .child(validation.cover_note),
                            ),
                    ),
            )
            .child(button(
                "build-pick-cover",
                Some(if modal.form.cover_override.is_some() || validation.has_cover {
                    "更换封面…"
                } else {
                    "选择图片…"
                }),
                Some("image"),
                ButtonStyle::Outline,
                true,
                cx.listener(|editor, _, window, cx| editor.pick_build_cover(window, cx)),
            ));

        // 音频与着色器状态卡
        let audio_row = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(ui(10.0))
            .px(ui(10.0))
            .py(ui(7.5))
            .rounded(px(theme::RADIUS))
            .border_1()
            .border_color(if validation.has_audio {
                rgb(theme::BORDER).into()
            } else {
                tone(theme::ERROR, 0.35)
            })
            .bg(rgb(theme::CANVAS))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(ui(8.0))
                    .child(icon(
                        "music",
                        13.5,
                        if validation.has_audio {
                            theme::BLUE_TEXT
                        } else {
                            theme::ERROR
                        },
                    ))
                    .child(
                        div()
                            .truncate()
                            .text_size(ui(11.5))
                            .text_color(rgb(if validation.has_audio {
                                theme::TEXT
                            } else {
                                theme::ERROR
                            }))
                            .child(validation.audio_note),
                    ),
            )
            .child(
                div()
                    .id("build-toggle-rebuild-all")
                    .flex()
                    .items_center()
                    .gap(ui(5.0))
                    .px(ui(8.0))
                    .h(ui(22.0))
                    .rounded(ui(4.0))
                    .cursor_pointer()
                    .border_1()
                    .border_color(if modal.form.rebuild_all_audio {
                        tone(theme::BLUE, 0.7)
                    } else {
                        rgb(theme::DIVIDER).into()
                    })
                    .bg(if modal.form.rebuild_all_audio {
                        tone(theme::BLUE, 0.22)
                    } else {
                        rgb(theme::CARD).into()
                    })
                    .on_click(cx.listener(|editor, _, _, cx| {
                        if let Some(modal) = &mut editor.build_modal {
                            modal.form.rebuild_all_audio = !modal.form.rebuild_all_audio;
                            cx.notify();
                        }
                    }))
                    .child(
                        div()
                            .text_size(ui(10.5))
                            .text_color(rgb(if modal.form.rebuild_all_audio {
                                theme::BLUE_TEXT
                            } else {
                                theme::MUTED
                            }))
                            .child(if modal.form.rebuild_all_audio {
                                "全量重编音轨"
                            } else {
                                "增量仅编本曲"
                            }),
                    ),
            );

        let shader_row = div()
            .flex()
            .flex_col()
            .gap(ui(6.0))
            .px(ui(10.0))
            .py(ui(8.0))
            .rounded(px(theme::RADIUS))
            .border_1()
            .border_color(rgb(theme::BORDER))
            .bg(rgb(theme::CANVAS))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(ui(8.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(ui(8.0))
                            .min_w_0()
                            .child(icon(
                                "shader-code",
                                13.0,
                                if modal.form.include_shader && has_shader_code {
                                    theme::BLUE_TEXT
                                } else {
                                    theme::MUTED
                                },
                            ))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(ui(11.5))
                                    .text_color(rgb(theme::TEXT))
                                    .child(validation.shader_note),
                            ),
                    )
                    .when(has_shader_code, |row| {
                        row.child(
                            div()
                                .id("build-toggle-shader")
                                .px(ui(8.0))
                                .h(ui(22.0))
                                .flex()
                                .items_center()
                                .rounded(ui(4.0))
                                .cursor_pointer()
                                .border_1()
                                .border_color(if modal.form.include_shader {
                                    tone(theme::BLUE, 0.7)
                                } else {
                                    rgb(theme::DIVIDER).into()
                                })
                                .bg(if modal.form.include_shader {
                                    tone(theme::BLUE, 0.22)
                                } else {
                                    rgb(theme::CARD).into()
                                })
                                .on_click(cx.listener(|editor, _, _, cx| {
                                    if let Some(modal) = &mut editor.build_modal {
                                        modal.form.include_shader = !modal.form.include_shader;
                                        cx.notify();
                                    }
                                }))
                                .child(
                                    div()
                                        .text_size(ui(10.5))
                                        .text_color(rgb(if modal.form.include_shader {
                                            theme::BLUE_TEXT
                                        } else {
                                            theme::MUTED
                                        }))
                                        .child(if modal.form.include_shader {
                                            "实装背景 ✓"
                                        } else {
                                            "跳过背景"
                                        }),
                                ),
                        )
                    }),
            )
            .when(has_shader_code && modal.form.include_shader, |box_div| {
                box_div.child(modal.form.shader_bg_name.clone())
            });

        let body = div()
            .flex()
            .flex_col()
            .gap(ui(11.0))
            .px(ui(18.0))
            .py(ui(14.0))
            .child(
                div()
                    .flex()
                    .gap(ui(10.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(form_block("曲目模块 ID（英文标识）", modal.form.song_id.clone())),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(form_block("显示曲名", modal.form.display_name.clone())),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(ui(5.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(ui(11.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(theme::MUTED))
                                    .child("世界"),
                            )
                            .child(
                                div()
                                    .text_size(ui(10.5))
                                    .text_color(rgb(if self.project_meta.world.trim()
                                        == validation.world_id
                                    {
                                        theme::GREEN
                                    } else {
                                        theme::MUTED
                                    }))
                                    .child(
                                        if self.project_meta.world.trim() == validation.world_id {
                                            "来自工程信息 ✓"
                                        } else if self.project_meta.world.trim().is_empty() {
                                            "构建时将加入所选世界并写入工程信息"
                                        } else {
                                            "构建时将加入所选世界并更新工程信息"
                                        },
                                    ),
                            ),
                    )
                    .child(world_selector_row),
            )
            .child(cover_row)
            .child(audio_row)
            .child(shader_row);

        let can_start = validation.error.is_none();
        let footer = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(ui(12.0))
            .px(ui(18.0))
            .py(ui(12.0))
            .border_t_1()
            .border_color(rgb(theme::BORDER))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_size(ui(11.5))
                    .text_color(rgb(if can_start {
                        theme::MUTED
                    } else {
                        theme::ERROR
                    }))
                    .child(validation.error.unwrap_or_else(|| {
                        "将生成谱面、字形、封面、轨道图集与 96 kbps OGG 并写入游戏包".to_owned()
                    })),
            )
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(ui(8.0))
                    .child(button(
                        "build-cancel",
                        Some("取消"),
                        None,
                        ButtonStyle::Outline,
                        true,
                        cx.listener(|editor, _, window, cx| editor.close_build_modal(window, cx)),
                    ))
                    .child(button(
                        "build-start",
                        Some("开始构建"),
                        Some("build"),
                        ButtonStyle::Primary,
                        can_start,
                        cx.listener(|editor, _, _, cx| editor.start_game_build(cx)),
                    )),
            );

        div()
            .id("build-config-panel")
            .w(px(scaled(548.0)))
            .max_w_full()
            .flex()
            .flex_col()
            .rounded(px(scaled(8.0)))
            .border_1()
            .border_color(rgb(theme::DIVIDER))
            .bg(rgb(theme::CARD))
            .shadow_lg()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|editor, _, _, cx| {
                    if let Some(modal) = &mut editor.build_modal
                        && modal.form.world_dropdown_open
                    {
                        modal.form.world_dropdown_open = false;
                        cx.notify();
                    }
                    cx.stop_propagation();
                }),
            )
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
            .on_scroll_wheel(|_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .child(header)
            .child(body)
            .child(footer)
    }

    fn render_build_progress_panel(&self, modal: &BuildModal, cx: &mut Context<Self>) -> Stateful<Div> {
        let is_running = matches!(modal.phase, BuildPhase::Running);
        let is_ok = matches!(modal.phase, BuildPhase::Succeeded(_));
        let is_err = matches!(modal.phase, BuildPhase::Failed { .. });

        let accent = if is_err {
            theme::ERROR
        } else if is_ok {
            theme::GREEN
        } else {
            theme::ORB_BLUE
        };

        let elapsed = modal.elapsed().as_secs_f32();
        let mins = (elapsed / 60.0).floor() as u32;
        let secs = elapsed % 60.0;
        let elapsed_str = format!("{mins:02}:{secs:04.1}");
        let pulse_alpha = 0.55 + 0.45 * modal.pulse_t.sin();
        let song_id = modal.form.song_id.read(cx).text().trim().to_owned();

        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .px(ui(18.0))
            .py(ui(12.0))
            .border_b_1()
            .border_color(rgb(BORDER_SOFT))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(ui(9.0))
                    .child(
                        div()
                            .size(ui(7.5))
                            .rounded_full()
                            .bg(tone(accent, if is_running { pulse_alpha } else { 1.0 })),
                    )
                    .child(
                        div()
                            .font_family(theme::MONO)
                            .text_size(ui(11.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(theme::BRIGHT))
                            .child("ADRB // GAME BUILD"),
                    )
                    .child(div().text_color(rgb(theme::DIVIDER)).child("|"))
                    .child(
                        div()
                            .font_family(theme::MONO)
                            .text_size(ui(11.0))
                            .text_color(rgb(theme::MUTED))
                            .child(format!("TARGET: {song_id}")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(ui(8.0))
                    .font_family(theme::MONO)
                    .text_size(ui(11.0))
                    .child(div().text_color(rgb(MUTED_DIM)).child("ELAPSED"))
                    .child(
                        div()
                            .text_color(rgb(theme::BRIGHT))
                            .font_weight(FontWeight::MEDIUM)
                            .child(elapsed_str),
                    ),
            );

        // 顶部总览区：双星进度环 + 主状态信息 + 实时指标
        let pct_int = modal.display_progress.round().clamp(0.0, 100.0) as i32;
        let orbit_draw = BuildOrbitDraw {
            progress: modal.display_progress,
            orb_angle: modal.orb_angle,
            merge_t: modal.merge_t,
            is_ok,
            is_err,
            shockwaves: modal.shockwaves.clone(),
        };

        let orbital_ring = div()
            .relative()
            .size(ui(108.0))
            .flex_shrink_0()
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| paint_build_orbit(window, bounds, &orbit_draw),
                )
                .size_full(),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .child(
                                div()
                                    .font_family(theme::MONO)
                                    .text_size(ui(22.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(theme::BRIGHT))
                                    .child(format!("{pct_int}")),
                            )
                            .child(
                                div()
                                    .font_family(theme::MONO)
                                    .text_size(ui(10.5))
                                    .text_color(rgb(theme::MUTED))
                                    .ml(ui(1.0))
                                    .child("%"),
                            ),
                    )
                    .child(
                        div()
                            .font_family(theme::MONO)
                            .text_size(ui(9.0))
                            .text_color(rgb(accent))
                            .child(if is_err {
                                "HALTED"
                            } else if is_ok {
                                "READY"
                            } else {
                                modal.active_stage.code()
                            }),
                    ),
            );

        let bar_ratio = (modal.display_progress / 100.0).clamp(0.0, 1.0);
        let metric_labels = [
            ("曲目", modal.metrics[BuildMetricKey::Charts as usize].clone()),
            ("字形", modal.metrics[BuildMetricKey::Glyphs as usize].clone()),
            (
                "图集",
                modal.metrics[BuildMetricKey::TrackAtlas as usize].clone(),
            ),
            (
                "音轨",
                modal.metrics[BuildMetricKey::AudioClips as usize].clone(),
            ),
        ];

        let mut metrics_row = div().flex().flex_wrap().gap(ui(6.0)).mt(ui(6.0));
        for (label, value) in metric_labels {
            metrics_row = metrics_row.child(
                div()
                    .flex()
                    .items_center()
                    .gap(ui(5.0))
                    .px(ui(7.0))
                    .py(ui(2.5))
                    .rounded(ui(4.0))
                    .bg(rgb(CMD_BG))
                    .border_1()
                    .border_color(rgb(BORDER_SOFT))
                    .child(
                        div()
                            .text_size(ui(10.5))
                            .text_color(rgb(MUTED_DIM))
                            .child(label),
                    )
                    .child(
                        div()
                            .font_family(theme::MONO)
                            .text_size(ui(10.5))
                            .text_color(rgb(if value.is_some() {
                                theme::BRIGHT
                            } else {
                                MUTED_DIM
                            }))
                            .child(value.unwrap_or_else(|| "—".into())),
                    ),
            );
        }

        let overview_card = div()
            .flex()
            .items_center()
            .gap(ui(16.0))
            .p(ui(14.0))
            .rounded(px(scaled(7.0)))
            .bg(rgb(SURFACE_DARK))
            .border_1()
            .border_color(rgb(BORDER_SOFT))
            .child(orbital_ring)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .flex_col()
                    .gap(ui(6.0))
                    .child(
                        div()
                            .truncate()
                            .text_size(ui(14.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(theme::BRIGHT))
                            .child(modal.headline.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(ui(6.0))
                            .px(ui(9.0))
                            .py(ui(4.0))
                            .rounded(ui(4.0))
                            .bg(rgb(CMD_BG))
                            .border_1()
                            .border_color(rgb(theme::BORDER))
                            .child(
                                div()
                                    .font_family(theme::MONO)
                                    .text_size(ui(10.5))
                                    .text_color(rgb(accent))
                                    .child("❯"),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .min_w_0()
                                    .font_family(theme::MONO)
                                    .text_size(ui(11.0))
                                    .text_color(rgb(theme::TEXT))
                                    .child(modal.current_detail.clone()),
                            ),
                    )
                    .child(
                        div()
                            .h(ui(4.0))
                            .w_full()
                            .rounded_full()
                            .bg(rgb(0x1f1f26))
                            .overflow_hidden()
                            .child(
                                div()
                                    .h_full()
                                    .w(gpui::relative(bar_ratio))
                                    .bg(rgb(accent)),
                            ),
                    )
                    .child(metrics_row),
            );

        // 6 阶段管线网格（2 行 × 3 列）
        let mut stages_grid = div().flex().flex_col().gap(ui(6.0));
        for row_chunk in BuildStage::ALL.chunks(3) {
            let mut row = div().flex().gap(ui(6.0));
            for &stage in row_chunk {
                let state = &modal.stage_states[stage.index()];
                let (bg, border, badge_text, badge_color, title_color, right_note) = match state {
                    StageCellState::Pending => (
                        NODE_IDLE_BG,
                        BORDER_SOFT,
                        stage.code().to_owned(),
                        MUTED_DIM,
                        MUTED_DIM,
                        stage.subtitle().to_owned(),
                    ),
                    StageCellState::Active => (
                        NODE_ACTIVE_BG,
                        theme::ORB_BLUE,
                        stage.code().to_owned(),
                        theme::ORB_BLUE,
                        theme::BRIGHT,
                        "进行中…".to_owned(),
                    ),
                    StageCellState::Done { elapsed, summary } => (
                        NODE_DONE_BG,
                        theme::GREEN,
                        "✓".to_owned(),
                        theme::GREEN,
                        theme::BRIGHT,
                        format!("{summary} · {:.2}s", elapsed.as_secs_f32()),
                    ),
                    StageCellState::Failed => (
                        NODE_ERR_BG,
                        theme::ERROR,
                        "✕".to_owned(),
                        theme::ERROR,
                        theme::ERROR,
                        "失败".to_owned(),
                    ),
                };

                row = row.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(ui(8.0))
                        .px(ui(9.0))
                        .py(ui(7.0))
                        .rounded(px(theme::RADIUS))
                        .bg(rgb(bg))
                        .border_1()
                        .border_color(tone(border, 0.55))
                        .child(
                            div()
                                .size(ui(22.0))
                                .flex_shrink_0()
                                .rounded_full()
                                .border_1()
                                .border_color(rgb(border))
                                .flex()
                                .items_center()
                                .justify_center()
                                .font_family(theme::MONO)
                                .text_size(ui(10.0))
                                .text_color(rgb(badge_color))
                                .child(badge_text),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_1()
                                .min_w_0()
                                .flex_col()
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(ui(11.5))
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(rgb(title_color))
                                        .child(stage.title()),
                                )
                                .child(
                                    div()
                                        .truncate()
                                        .font_family(theme::MONO)
                                        .text_size(ui(9.5))
                                        .text_color(rgb(MUTED_DIM))
                                        .child(right_note),
                                ),
                        ),
                );
            }
            stages_grid = stages_grid.child(row);
        }

        // 实时日志 / 完整产物检视区
        let succeeded_summary = match &modal.phase {
            BuildPhase::Succeeded(summary) => Some(summary),
            _ => None,
        };
        let show_artifacts = succeeded_summary.is_some() && modal.result_tab == ResultTab::Artifacts;
        let scan_t = modal.scan_t;
        let stream_height = if show_artifacts {
            if modal.log_expanded {
                ui(380.0)
            } else {
                ui(260.0)
            }
        } else if modal.log_expanded {
            ui(172.0)
        } else {
            ui(98.0)
        };

        let header_left = if let Some(summary) = succeeded_summary {
            let mut added_cnt = 0usize;
            let mut modified_cnt = 0usize;
            let mut removed_cnt = 0usize;
            let mut unchanged_cnt = 0usize;
            for artifact in &summary.artifacts {
                match artifact.status {
                    ArtifactStatus::Added => added_cnt += 1,
                    ArtifactStatus::Modified => modified_cnt += 1,
                    ArtifactStatus::Removed => removed_cnt += 1,
                    ArtifactStatus::Unchanged => unchanged_cnt += 1,
                }
            }
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .gap(ui(6.0))
                .child(inspect_tab_button(
                    "build-tab-artifacts",
                    format!("构建产物 ({})", summary.artifacts.len()),
                    modal.result_tab == ResultTab::Artifacts,
                    cx.listener(|editor, _, _, cx| {
                        if let Some(modal) = &mut editor.build_modal {
                            modal.result_tab = ResultTab::Artifacts;
                            cx.notify();
                        }
                    }),
                ))
                .child(inspect_tab_button(
                    "build-tab-logs",
                    format!("构建日志 ({})", modal.logs.len()),
                    modal.result_tab == ResultTab::Logs,
                    cx.listener(|editor, _, _, cx| {
                        if let Some(modal) = &mut editor.build_modal {
                            modal.result_tab = ResultTab::Logs;
                            cx.notify();
                        }
                    }),
                ))
                .when(show_artifacts, |bar| {
                    bar.child(div().w(px(1.0)).h(ui(11.0)).bg(rgb(theme::BORDER)))
                        .when(added_cnt > 0, |bar| {
                            bar.child(count_chip(format!("+{added_cnt} 新增"), theme::GREEN))
                        })
                        .when(modified_cnt > 0, |bar| {
                            bar.child(count_chip(format!("~{modified_cnt} 修改"), theme::BLUE_TEXT))
                        })
                        .when(removed_cnt > 0, |bar| {
                            bar.child(count_chip(format!("-{removed_cnt} 删除"), theme::ERROR))
                        })
                        .when(unchanged_cnt > 0, |bar| {
                            bar.child(count_chip(format!("{unchanged_cnt} 未改动"), theme::MUTED))
                        })
                })
        } else {
            div()
                .flex()
                .items_center()
                .gap(ui(8.0))
                .text_color(rgb(theme::MUTED))
                .child("BUILD LOG")
                .child(
                    div()
                        .px(ui(5.0))
                        .py(ui(1.0))
                        .rounded(ui(3.0))
                        .bg(rgb(0x191920))
                        .child(format!("{} lines", modal.logs.len())),
                )
        };

        let header_right = if show_artifacts {
            let changed_paths: Vec<String> = succeeded_summary
                .into_iter()
                .flat_map(|s| s.artifacts.iter())
                .filter(|a| a.status != ArtifactStatus::Unchanged)
                .map(|a| a.path.clone())
                .collect();
            let has_expanded = !modal.expanded_artifacts.is_empty();
            let toggle_size_label = if modal.log_expanded {
                "收起面板 ▴"
            } else {
                "放大面板 ▾"
            };
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(ui(10.0))
                .when(!changed_paths.is_empty() || has_expanded, |right| {
                    let expand_label = if has_expanded { "全部收起" } else { "展开变动" };
                    right.child(
                        div()
                            .id("build-toggle-all-artifacts")
                            .cursor_pointer()
                            .text_color(rgb(theme::MUTED))
                            .hover(|s| s.text_color(rgb(theme::BRIGHT)))
                            .on_click(cx.listener(move |editor, _, _, cx| {
                                if let Some(modal) = &mut editor.build_modal {
                                    if !modal.expanded_artifacts.is_empty() {
                                        modal.expanded_artifacts.clear();
                                    } else {
                                        modal.expanded_artifacts =
                                            changed_paths.iter().cloned().collect();
                                    }
                                    cx.notify();
                                }
                            }))
                            .child(expand_label),
                    )
                })
                .child(
                    div()
                        .id("build-toggle-log")
                        .cursor_pointer()
                        .text_color(rgb(theme::MUTED))
                        .hover(|s| s.text_color(rgb(theme::BRIGHT)))
                        .on_click(cx.listener(|editor, _, _, cx| {
                            if let Some(modal) = &mut editor.build_modal {
                                modal.log_expanded = !modal.log_expanded;
                                cx.notify();
                            }
                        }))
                        .child(toggle_size_label),
                )
        } else {
            let toggle_label = if modal.log_expanded {
                "收起日志 ▴"
            } else {
                "展开日志 ▾"
            };
            let copy_label = if modal.copied_at.is_some() {
                "已复制 ✓"
            } else {
                "复制日志"
            };
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .gap(ui(10.0))
                .child(
                    div()
                        .id("build-copy-log")
                        .cursor_pointer()
                        .text_color(rgb(theme::MUTED))
                        .hover(|s| s.text_color(rgb(theme::BRIGHT)))
                        .on_click(cx.listener(|editor, _, _, cx| {
                            if let Some(modal) = &mut editor.build_modal {
                                let text = modal.all_logs_text();
                                cx.write_to_clipboard(ClipboardItem::new_string(text));
                                modal.copied_at = Some(Instant::now());
                                cx.notify();
                            }
                        }))
                        .child(copy_label),
                )
                .child(
                    div()
                        .id("build-toggle-log")
                        .cursor_pointer()
                        .text_color(rgb(theme::MUTED))
                        .hover(|s| s.text_color(rgb(theme::BRIGHT)))
                        .on_click(cx.listener(|editor, _, _, cx| {
                            if let Some(modal) = &mut editor.build_modal {
                                modal.log_expanded = !modal.log_expanded;
                                cx.notify();
                            }
                        }))
                        .child(toggle_label),
                )
        };

        let body_stream = if let (true, Some(summary)) = (show_artifacts, succeeded_summary) {
            render_artifacts_view(summary, modal, stream_height, cx)
        } else {
            let mut log_list = div()
                .id("build-log-stream")
                .track_scroll(&modal.log_scroll)
                .h(stream_height)
                .overflow_y_scroll()
                .px(ui(12.0))
                .py(ui(8.0))
                .font_family(theme::MONO)
                .text_size(ui(10.5))
                .line_height(ui(16.0))
                .flex()
                .flex_col()
                .gap(ui(2.0));
            for line in &modal.logs {
                let color = match line.kind {
                    LogKind::Cmd => theme::BLUE_TEXT,
                    LogKind::Info => theme::MUTED,
                    LogKind::Ok => theme::GREEN,
                    LogKind::Err => theme::ERROR,
                };
                log_list = log_list.child(div().text_color(rgb(color)).child(line.text.clone()));
            }
            log_list
        };

        let terminal = div()
            .relative()
            .w_full()
            .rounded(px(theme::RADIUS))
            .bg(rgb(SURFACE_DARK))
            .border_1()
            .border_color(rgb(BORDER_SOFT))
            .overflow_hidden()
            .when(is_running, |term| {
                term.child(
                    div().h(px(1.5)).w_full().child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, _, window, _| {
                                let beam_w = f32::from(bounds.size.width) * 0.34;
                                let x = f32::from(bounds.origin.x)
                                    + (f32::from(bounds.size.width) + beam_w) * scan_t
                                    - beam_w;
                                rect(
                                    window,
                                    Bounds {
                                        origin: point(px(x), bounds.origin.y),
                                        size: size(px(beam_w), bounds.size.height),
                                    },
                                    0.0,
                                    tone(theme::ORB_BLUE, 0.72),
                                );
                            },
                        )
                        .size_full(),
                    ),
                )
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(ui(8.0))
                    .px(ui(12.0))
                    .py(ui(6.0))
                    .border_b_1()
                    .border_color(rgb(BORDER_SOFT))
                    .font_family(theme::MONO)
                    .text_size(ui(10.0))
                    .child(header_left)
                    .child(header_right),
            )
            .child(body_stream);

        // 底部状态与动作条
        let footer = match &modal.phase {
            BuildPhase::Running => div()
                .flex()
                .items_center()
                .justify_between()
                .px(ui(18.0))
                .py(ui(12.0))
                .border_t_1()
                .border_color(rgb(BORDER_SOFT))
                .child(
                    div()
                        .text_size(ui(11.5))
                        .text_color(rgb(theme::MUTED))
                        .child("全部资源正在暂存区构建，所有校验与音频编码完成后才会写入游戏包…"),
                ),
            BuildPhase::Succeeded(summary) => div()
                .flex()
                .items_center()
                .justify_between()
                .gap(ui(12.0))
                .px(ui(18.0))
                .py(ui(12.0))
                .border_t_1()
                .border_color(tone(theme::GREEN, 0.35))
                .bg(tone(theme::GREEN, 0.06))
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .min_w_0()
                        .items_center()
                        .gap(ui(8.0))
                        .child(icon("check", 14.0, theme::GREEN))
                        .child(
                            div()
                                .truncate()
                                .text_size(ui(11.5))
                                .text_color(rgb(theme::BRIGHT))
                                .child(format!(
                                    "实装成功 · {} 首曲目 / {} 字形 (+{}) / {}×{} 图集 / 音轨 {} 编 {} 复 {} 清理",
                                    summary.total_charts,
                                    summary.total_glyphs,
                                    summary.added_glyphs,
                                    summary.atlas_dimensions.0,
                                    summary.atlas_dimensions.1,
                                    summary.encoded_clips,
                                    summary.reused_clips,
                                    summary.removed_clips,
                                )),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap(ui(8.0))
                        .child(button(
                            "build-back-config",
                            Some("重新配置"),
                            None,
                            ButtonStyle::Outline,
                            true,
                            cx.listener(|editor, _, _, cx| {
                                if let Some(modal) = &mut editor.build_modal {
                                    modal.phase = BuildPhase::Configure;
                                    cx.notify();
                                }
                            }),
                        ))
                        .child(button(
                            "build-done",
                            Some("完成"),
                            Some("check"),
                            ButtonStyle::Primary,
                            true,
                            cx.listener(|editor, _, window, cx| {
                                editor.close_build_modal(window, cx)
                            }),
                        )),
                ),
            BuildPhase::Failed { stage, error } => div()
                .flex()
                .items_center()
                .justify_between()
                .gap(ui(12.0))
                .px(ui(18.0))
                .py(ui(12.0))
                .border_t_1()
                .border_color(tone(theme::ERROR, 0.35))
                .bg(tone(theme::ERROR, 0.07))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(ui(11.5))
                        .text_color(rgb(theme::ERROR))
                        .child(format!(
                            "[{}] 已安全回滚，未修改游戏包 · {error}",
                            stage.title()
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap(ui(8.0))
                        .child(button(
                            "build-fail-config",
                            Some("返回配置"),
                            None,
                            ButtonStyle::Outline,
                            true,
                            cx.listener(|editor, _, _, cx| {
                                if let Some(modal) = &mut editor.build_modal {
                                    modal.phase = BuildPhase::Configure;
                                    cx.notify();
                                }
                            }),
                        ))
                        .child(button(
                            "build-retry",
                            Some("重试构建"),
                            Some("refresh"),
                            ButtonStyle::Primary,
                            true,
                            cx.listener(|editor, _, _, cx| editor.start_game_build(cx)),
                        )),
                ),
            BuildPhase::Configure => div(),
        };

        let panel_width = if is_ok { scaled(760.0) } else { scaled(640.0) };
        div()
            .id("build-progress-panel")
            .w(px(panel_width))
            .max_w_full()
            .flex()
            .flex_col()
            .rounded(px(scaled(8.0)))
            .border_1()
            .border_color(rgb(theme::DIVIDER))
            .bg(rgb(BG_PANEL))
            .shadow_lg()
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
            .on_scroll_wheel(|_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .child(header)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(ui(12.0))
                    .px(ui(18.0))
                    .py(ui(14.0))
                    .child(overview_card)
                    .child(stages_grid)
                    .child(terminal),
            )
            .child(footer)
    }
}

fn form_block(label: &'static str, input: Entity<TextField>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(ui(5.0))
        .child(
            div()
                .text_size(ui(11.5))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(theme::MUTED))
                .child(label),
        )
        .child(input)
}

struct BuildOrbitDraw {
    progress: f32,
    orb_angle: f32,
    merge_t: f32,
    is_ok: bool,
    is_err: bool,
    shockwaves: Vec<(f32, f32, u32)>,
}

fn paint_build_orbit(window: &mut Window, bounds: Bounds<Pixels>, draw: &BuildOrbitDraw) {
    let w = f32::from(bounds.size.width);
    let h = f32::from(bounds.size.height);
    let half = w.min(h) * 0.5;
    if half <= 2.0 {
        return;
    }
    let center = point(
        px(f32::from(bounds.origin.x) + w * 0.5),
        px(f32::from(bounds.origin.y) + h * 0.5),
    );
    let outer_r = half * 0.86;
    let progress_r = half * 0.74;
    let orb_r = half * 0.56 * (1.0 - 0.55 * draw.merge_t * draw.merge_t);

    // 48 刻度盘
    for i in 0..48 {
        let a = (i as f32 / 48.0) * TAU - FRAC_PI_2;
        let major = i % 12 == 0;
        let r1 = outer_r - scaled(if major { 5.5 } else { 2.8 });
        let mut tick = PathBuilder::stroke(px(if major { 1.4 } else { 0.9 }));
        tick.move_to(polar(center, r1, a));
        tick.line_to(polar(center, outer_r, a));
        path(window, tick, tone(theme::WHITE, if major { 0.24 } else { 0.08 }));
    }

    // 进度底环
    paint_arc(
        window,
        center,
        progress_r,
        0.0,
        TAU,
        scaled(2.6),
        tone(theme::WHITE, 0.07),
        56,
    );

    // 进度弧
    let pct = (draw.progress / 100.0).clamp(0.0, 1.0);
    if pct > 0.002 {
        let segments = ((pct * 48.0).ceil() as usize).max(2);
        let start_a = -FRAC_PI_2;
        let span = pct * TAU;
        for i in 0..segments {
            let t0 = i as f32 / segments as f32;
            let t1 = (i + 1) as f32 / segments as f32;
            let mid = (t0 + t1) * 0.5;
            let color = if draw.is_err {
                theme::ERROR
            } else if draw.is_ok {
                theme::GREEN
            } else if mid < 0.5 {
                lerp_rgb(theme::ORB_RED, theme::BLUE_TRACK, mid * 2.0)
            } else {
                lerp_rgb(theme::BLUE_TRACK, theme::ORB_BLUE, (mid - 0.5) * 2.0)
            };
            paint_arc(
                window,
                center,
                progress_r,
                start_a + t0 * span,
                start_a + t1 * span + 0.015,
                scaled(2.8),
                rgb(color).into(),
                2,
            );
        }
    }

    // 冲击波
    for &(radius_frac, alpha, color) in &draw.shockwaves {
        paint_arc(
            window,
            center,
            radius_frac * half,
            0.0,
            TAU,
            1.4,
            tone(color, alpha.clamp(0.0, 1.0)),
            40,
        );
    }

    // 红蓝双球
    let red_col = if draw.is_ok { theme::GREEN } else { theme::ORB_RED };
    let blue_col = if draw.is_err {
        theme::ERROR
    } else {
        theme::ORB_BLUE
    };
    paint_orb(window, center, orb_r, draw.orb_angle, red_col);
    paint_orb(window, center, orb_r, draw.orb_angle + std::f32::consts::PI, blue_col);
}

fn paint_orb(window: &mut Window, center: Point<Pixels>, orbit_r: f32, angle: f32, color: u32) {
    let steps = 10;
    for i in (1..=steps).rev() {
        let frac = i as f32 / steps as f32;
        let pos = polar(center, orbit_r, angle - frac * 0.65);
        let r = scaled(3.2) * (1.0 - frac * 0.72);
        paint_circle(window, pos, r, tone(color, (1.0 - frac) * 0.32));
    }
    let pos = polar(center, orbit_r, angle);
    paint_circle(window, pos, scaled(7.5), tone(color, 0.18));
    paint_circle(window, pos, scaled(4.2), rgb(color).into());
}

fn paint_arc(
    window: &mut Window,
    center: Point<Pixels>,
    radius: f32,
    start: f32,
    end: f32,
    stroke: f32,
    color: Hsla,
    segments: usize,
) {
    let segments = segments.max(1);
    let mut builder = PathBuilder::stroke(px(stroke));
    builder.move_to(polar(center, radius, start));
    for i in 1..=segments {
        let t = i as f32 / segments as f32;
        builder.line_to(polar(center, radius, start + (end - start) * t));
    }
    path(window, builder, color);
}

fn paint_circle(window: &mut Window, center: Point<Pixels>, radius: f32, color: Hsla) {
    let d = radius * 2.0;
    rect(
        window,
        Bounds {
            origin: point(
                px(f32::from(center.x) - radius),
                px(f32::from(center.y) - radius),
            ),
            size: size(px(d), px(d)),
        },
        radius,
        color,
    );
}

fn polar(center: Point<Pixels>, radius: f32, angle: f32) -> Point<Pixels> {
    point(
        px(f32::from(center.x) + angle.cos() * radius),
        px(f32::from(center.y) + angle.sin() * radius),
    )
}

fn lerp_rgb(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |shift: u32| -> u32 {
        let ca = ((a >> shift) & 0xff) as f32;
        let cb = ((b >> shift) & 0xff) as f32;
        (ca + (cb - ca) * t).round().clamp(0.0, 255.0) as u32
    };
    (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

fn inspect_tab_button(
    id: &'static str,
    label: String,
    active: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .px(ui(8.0))
        .py(ui(2.5))
        .rounded(ui(4.0))
        .cursor_pointer()
        .bg(if active {
            tone(theme::BLUE, 0.20)
        } else {
            gpui::transparent_black()
        })
        .border_1()
        .border_color(if active {
            tone(theme::BLUE, 0.45)
        } else {
            gpui::transparent_black()
        })
        .text_color(rgb(if active { theme::BRIGHT } else { theme::MUTED }))
        .hover(move |s| {
            s.bg(if active {
                tone(theme::BLUE, 0.28)
            } else {
                rgb(theme::HOVER).into()
            })
        })
        .on_click(on_click)
        .child(label)
}

fn count_chip(label: String, color: u32) -> Div {
    div()
        .px(ui(6.0))
        .py(ui(1.5))
        .rounded(ui(3.0))
        .bg(tone(color, 0.13))
        .text_size(ui(9.5))
        .text_color(rgb(color))
        .child(label)
}

fn render_artifacts_view(
    summary: &BuildSummary,
    modal: &BuildModal,
    height: Pixels,
    cx: &mut Context<Editor>,
) -> Stateful<Div> {
    let mut list = div()
        .id("build-artifacts-list")
        .track_scroll(&modal.artifact_scroll)
        .h(height)
        .overflow_y_scroll()
        .p(ui(8.0))
        .flex()
        .flex_col()
        .gap(ui(5.0));

    if summary.artifacts.is_empty() {
        return list.child(
            div()
                .px(ui(10.0))
                .py(ui(16.0))
                .text_size(ui(11.5))
                .text_color(rgb(theme::MUTED))
                .child("本次构建未产生文件产物"),
        );
    }

    for (idx, artifact) in summary.artifacts.iter().enumerate() {
        let expanded = modal.expanded_artifacts.contains(&artifact.path);
        let toggle_path = artifact.path.clone();

        let (status_label, status_color) = match artifact.status {
            ArtifactStatus::Added => ("新增", theme::GREEN),
            ArtifactStatus::Modified => ("修改", theme::BLUE_TEXT),
            ArtifactStatus::Removed => ("删除", theme::ERROR),
            ArtifactStatus::Unchanged => ("未改动", theme::MUTED),
        };

        let (dir_part, file_part) = match artifact.path.rsplit_once('/') {
            Some((dir, file)) => (format!("{dir}/"), file.to_owned()),
            None => (String::new(), artifact.path.clone()),
        };

        let right_summary = match &artifact.detail {
            ArtifactDetail::TextDiff {
                added_lines,
                removed_lines,
                ..
            } => {
                let mut row = div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(ui(6.0))
                    .font_family(theme::MONO)
                    .text_size(ui(10.0));
                if *added_lines > 0 {
                    row = row.child(div().text_color(rgb(theme::GREEN)).child(format!("+{added_lines}")));
                }
                if *removed_lines > 0 {
                    row = row.child(div().text_color(rgb(theme::ERROR)).child(format!("-{removed_lines}")));
                }
                if let Some(size) = artifact.new_size.or(artifact.old_size) {
                    row = row.child(div().text_color(rgb(MUTED_DIM)).child(format_bytes(size)));
                }
                row
            }
            ArtifactDetail::TextPreview { total_lines, .. } => {
                let size_txt = artifact
                    .new_size
                    .map(format_bytes)
                    .unwrap_or_default();
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(ui(6.0))
                    .font_family(theme::MONO)
                    .text_size(ui(10.0))
                    .text_color(rgb(MUTED_DIM))
                    .child(format!("无改动 · {total_lines} 行 · {size_txt}"))
            }
            ArtifactDetail::Binary {
                old_size,
                new_size,
                old_dimensions,
                new_dimensions,
                ..
            } => {
                let size_text = match (old_size, new_size) {
                    (Some(old), Some(new)) if old == new => {
                        if artifact.status == ArtifactStatus::Unchanged {
                            format!("{} · 字节一致", format_bytes(*new))
                        } else {
                            format!("{} → {} (同大小)", format_bytes(*old), format_bytes(*new))
                        }
                    }
                    (Some(old), Some(new)) => {
                        format!("{} → {}", format_bytes(*old), format_bytes(*new))
                    }
                    (None, Some(new)) => format!("+{}", format_bytes(*new)),
                    (Some(old), None) => format!("-{}", format_bytes(*old)),
                    (None, None) => String::new(),
                };
                let dim_text = new_dimensions
                    .or(*old_dimensions)
                    .map(|(w, h)| format!("{w}×{h}"));
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(ui(6.0))
                    .font_family(theme::MONO)
                    .text_size(ui(10.0))
                    .text_color(rgb(if artifact.status == ArtifactStatus::Unchanged {
                        MUTED_DIM
                    } else {
                        theme::MUTED
                    }))
                    .when_some(dim_text, |row, d| row.child(d))
                    .child(size_text)
            }
        };

        let header_row = div()
            .id(("build-artifact-row", idx))
            .flex()
            .items_center()
            .justify_between()
            .gap(ui(8.0))
            .px(ui(9.0))
            .py(ui(6.0))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(theme::HOVER)))
            .on_click(cx.listener(move |editor, _, _, cx| {
                if let Some(modal) = &mut editor.build_modal {
                    if !modal.expanded_artifacts.remove(&toggle_path) {
                        modal.expanded_artifacts.insert(toggle_path.clone());
                    }
                    cx.notify();
                }
            }))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(ui(6.0))
                    .child(
                        icon("chevron-down", 10.5, theme::MUTED).when(!expanded, |chevron| {
                            chevron.with_transformation(Transformation::rotate(radians(-FRAC_PI_2)))
                        }),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .px(ui(5.5))
                            .py(ui(1.0))
                            .rounded(ui(3.0))
                            .bg(tone(status_color, 0.16))
                            .text_size(ui(9.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(status_color))
                            .child(status_label),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .px(ui(5.0))
                            .py(ui(1.0))
                            .rounded(ui(3.0))
                            .bg(rgb(0x191920))
                            .text_size(ui(9.5))
                            .text_color(rgb(theme::MUTED))
                            .child(artifact.category),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .items_baseline()
                            .truncate()
                            .font_family(theme::MONO)
                            .text_size(ui(10.5))
                            .when(!dir_part.is_empty(), |p| {
                                p.child(div().text_color(rgb(MUTED_DIM)).child(dir_part))
                            })
                            .child(
                                div()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(theme::BRIGHT))
                                    .child(file_part),
                            ),
                    ),
            )
            .child(right_summary);

        let card = div()
            .rounded(px(theme::RADIUS))
            .border_1()
            .border_color(if expanded {
                tone(status_color, 0.35)
            } else {
                rgb(BORDER_SOFT).into()
            })
            .bg(rgb(CMD_BG))
            .overflow_hidden()
            .child(header_row)
            .when(expanded, |card| {
                card.child(
                    div()
                        .border_t_1()
                        .border_color(rgb(BORDER_SOFT))
                        .bg(rgb(theme::CANVAS))
                        .child(render_artifact_detail(idx, artifact)),
                )
            });

        list = list.child(card);
    }

    list
}

fn render_artifact_detail(idx: usize, artifact: &BuildArtifact) -> Div {
    match &artifact.detail {
        ArtifactDetail::TextDiff {
            lines,
            total_lines,
            truncated_lines,
            ..
        } => {
            if lines.is_empty() {
                return div()
                    .px(ui(10.0))
                    .py(ui(8.0))
                    .font_family(theme::MONO)
                    .text_size(ui(10.5))
                    .text_color(rgb(theme::MUTED))
                    .child(format!("文本无行内容（共 {total_lines} 行）"));
            }
            let mut block = div()
                .id(("build-artifact-diff", idx))
                .max_h(ui(240.0))
                .overflow_scroll()
                .py(ui(4.0))
                .font_family(theme::MONO)
                .text_size(ui(10.0))
                .line_height(ui(15.5))
                .flex()
                .flex_col();

            for line in lines {
                let (bg, fg, prefix) = match line.kind {
                    DiffLineKind::Hunk => (tone(theme::BLUE, 0.14), theme::BLUE_TEXT, "@"),
                    DiffLineKind::Added => (tone(theme::GREEN, 0.12), theme::GREEN, "+"),
                    DiffLineKind::Removed => (tone(theme::ERROR, 0.12), theme::ERROR, "-"),
                    DiffLineKind::Context => (gpui::transparent_black(), theme::TEXT, " "),
                    DiffLineKind::Note => (tone(theme::WHITE, 0.04), theme::MUTED, " "),
                };
                let old_no = line
                    .old_line
                    .map_or_else(|| "    ".to_owned(), |n| format!("{n:>4}"));
                let new_no = line
                    .new_line
                    .map_or_else(|| "    ".to_owned(), |n| format!("{n:>4}"));

                let row = if matches!(line.kind, DiffLineKind::Hunk | DiffLineKind::Note) {
                    div()
                        .min_w_full()
                        .whitespace_nowrap()
                        .px(ui(10.0))
                        .py(ui(1.5))
                        .bg(bg)
                        .text_color(rgb(fg))
                        .child(line.text.clone())
                } else {
                    div()
                        .min_w_full()
                        .whitespace_nowrap()
                        .flex()
                        .items_center()
                        .px(ui(8.0))
                        .bg(bg)
                        .child(
                            div()
                                .flex_shrink_0()
                                .w(ui(34.0))
                                .text_color(rgb(MUTED_DIM))
                                .child(old_no),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .w(ui(34.0))
                                .text_color(rgb(MUTED_DIM))
                                .child(new_no),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .w(ui(14.0))
                                .text_color(rgb(fg))
                                .child(prefix),
                        )
                        .child(div().text_color(rgb(fg)).child(line.text.clone()))
                };
                block = block.child(row);
            }
            let _ = truncated_lines;
            div().child(block)
        }
        ArtifactDetail::TextPreview {
            total_lines,
            lines,
            truncated_lines,
        } => {
            let size_label = artifact
                .new_size
                .map(format_bytes)
                .unwrap_or_else(|| "0 B".to_owned());
            let mut block = div()
                .id(("build-artifact-preview", idx))
                .max_h(ui(180.0))
                .overflow_scroll()
                .py(ui(4.0))
                .font_family(theme::MONO)
                .text_size(ui(10.0))
                .line_height(ui(15.5))
                .flex()
                .flex_col();

            for (i, line) in lines.iter().enumerate() {
                block = block.child(
                    div()
                        .min_w_full()
                        .whitespace_nowrap()
                        .flex()
                        .items_center()
                        .px(ui(8.0))
                        .child(
                            div()
                                .flex_shrink_0()
                                .w(ui(36.0))
                                .text_color(rgb(MUTED_DIM))
                                .child(format!("{:>4}", i + 1)),
                        )
                        .child(div().text_color(rgb(theme::TEXT)).child(line.clone())),
                );
            }
            if *truncated_lines > 0 {
                block = block.child(
                    div()
                        .px(ui(10.0))
                        .py(ui(2.0))
                        .text_color(rgb(MUTED_DIM))
                        .child(format!("... 已省略剩余 {truncated_lines} 行 ...")),
                );
            }

            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .px(ui(10.0))
                        .py(ui(5.0))
                        .border_b_1()
                        .border_color(rgb(BORDER_SOFT))
                        .font_family(theme::MONO)
                        .text_size(ui(10.0))
                        .text_color(rgb(theme::MUTED))
                        .child(format!(
                            "内容与原文件完全一致 · 共 {total_lines} 行 · {size_label}"
                        )),
                )
                .child(block)
        }
        ArtifactDetail::Binary {
            old_size,
            new_size,
            old_sha256,
            new_sha256,
            old_dimensions,
            new_dimensions,
        } => {
            if artifact.status == ArtifactStatus::Unchanged {
                let mut parts = Vec::new();
                if let Some(size) = new_size {
                    parts.push(format!("大小 {}", format_bytes(*size)));
                }
                if let Some((w, h)) = new_dimensions {
                    parts.push(format!("尺寸 {w}×{h}"));
                }
                if let Some(hash) = new_sha256 {
                    parts.push(format!("SHA-256 #{hash}"));
                }
                return div()
                    .px(ui(10.0))
                    .py(ui(8.0))
                    .font_family(theme::MONO)
                    .text_size(ui(10.5))
                    .text_color(rgb(theme::MUTED))
                    .child(format!("二进制字节完全一致 · {}", parts.join(" · ")));
            }

            let format_meta = |size_opt: Option<u64>,
                               dim_opt: Option<(u32, u32)>,
                               hash_opt: Option<&str>| {
                let mut items = Vec::new();
                if let Some(size) = size_opt {
                    items.push(format!("大小 {}", format_bytes(size)));
                }
                if let Some((w, h)) = dim_opt {
                    items.push(format!("尺寸 {w}×{h}"));
                }
                if let Some(hash) = hash_opt {
                    items.push(format!("SHA-256 #{hash}"));
                }
                items.join(" · ")
            };

            let delta_note = match (*old_size, *new_size) {
                (Some(old), Some(new)) => {
                    let delta = new as i64 - old as i64;
                    let sign = if delta >= 0 { "+" } else { "-" };
                    Some(format!(
                        "@@ 二进制文件变更 · 体积变化 {sign}{} @@",
                        format_bytes(delta.unsigned_abs())
                    ))
                }
                (None, Some(new)) => Some(format!(
                    "@@ 新增二进制文件 · 体积 {} @@",
                    format_bytes(new)
                )),
                (Some(old), None) => Some(format!(
                    "@@ 已清理二进制文件 · 原体积 {} @@",
                    format_bytes(old)
                )),
                (None, None) => None,
            };

            div()
                .flex()
                .flex_col()
                .py(ui(4.0))
                .font_family(theme::MONO)
                .text_size(ui(10.0))
                .line_height(ui(16.0))
                .when_some(delta_note, |block, note| {
                    block.child(
                        div()
                            .px(ui(10.0))
                            .py(ui(1.5))
                            .bg(tone(theme::BLUE, 0.14))
                            .text_color(rgb(theme::BLUE_TEXT))
                            .child(note),
                    )
                })
                .when(old_size.is_some() || old_sha256.is_some(), |block| {
                    block.child(
                        div()
                            .px(ui(10.0))
                            .py(ui(1.5))
                            .bg(tone(theme::ERROR, 0.12))
                            .text_color(rgb(theme::ERROR))
                            .child(format!(
                                "- 旧: {}",
                                format_meta(*old_size, *old_dimensions, old_sha256.as_deref())
                            )),
                    )
                })
                .when(new_size.is_some() || new_sha256.is_some(), |block| {
                    block.child(
                        div()
                            .px(ui(10.0))
                            .py(ui(1.5))
                            .bg(tone(theme::GREEN, 0.12))
                            .text_color(rgb(theme::GREEN))
                            .child(format!(
                                "+ 新: {}",
                                format_meta(*new_size, *new_dimensions, new_sha256.as_deref())
                            )),
                    )
                })
        }
    }
}
