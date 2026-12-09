use std::{
    collections::{BTreeSet, HashMap},
    f32::consts::{FRAC_PI_2, TAU},
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use gpui::{
    AnyElement, App, Bounds, ClipboardItem, Context, Div, FontWeight, Hsla, Image, ImageFormat,
    ListHorizontalSizingBehavior, MouseButton, ObjectFit, PathBuilder, Pixels, Point, ScrollHandle,
    SharedString, Size, Stateful, Transformation, Window, canvas, div, img, point, prelude::*, px,
    radians, rgb, size, uniform_list,
};

use super::{
    Editor, ShaderCompileStatus, ViewportMode,
    metadata_modal::format_bytes,
    view::{ButtonStyle, button},
};
use crate::{
    builder::{
        ArtifactDetail, ArtifactStatus, BinaryMedia, BuildArtifact, BuildEvent, BuildMetricKey,
        BuildRequest, BuildStage, BuildSummary, DiffLineKind, LogKind, RepoBuildContext,
        inspect_repo_for_project, is_valid_identifier, preview_build, run_build, suggest_song_id,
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
const DIFF_DEL_FG: u32 = 0xff4d5e;
const ARTIFACT_HEADER_H: f32 = 34.0;
const DIFF_ROW_H: f32 = 20.0;
const DIFF_META_ROW_H: f32 = 24.0;
const MAX_LOGS: usize = 500;

pub(super) struct BuildForm {
    pub song_id: String,
    pub display_name: String,
    pub world_id: String,
    pub world_name: String,
    pub include_shader: bool,
    pub shader_bg_name: String,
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
    preview_generation: u64,
    preview_loading: bool,
    preview_artifacts: Vec<BuildArtifact>,
    preview_error: Option<SharedString>,
    preview_expanded: BTreeSet<String>,
    preview_scroll: ScrollHandle,
    image_cache: HashMap<(String, bool), Arc<Image>>,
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
            preview_generation: 0,
            preview_loading: false,
            preview_artifacts: Vec::new(),
            preview_error: None,
            preview_expanded: BTreeSet::new(),
            preview_scroll: ScrollHandle::new(),
            image_cache: HashMap::new(),
            copied_at: None,
            orb_angle: 0.0,
            merge_t: 0.0,
            pulse_t: 0.0,
            scan_t: 0.0,
            last_anim: None,
            shockwaves: Vec::new(),
        }
    }

    fn rebuild_image_cache(&mut self, artifacts: &[BuildArtifact]) {
        let mut cache = HashMap::new();
        for artifact in artifacts {
            if let ArtifactDetail::Binary {
                media: Some(BinaryMedia::Image { old_png, new_png }),
                ..
            } = &artifact.detail
            {
                if let Some(bytes) = old_png {
                    cache.insert(
                        (artifact.path.clone(), false),
                        Arc::new(Image::from_bytes(ImageFormat::Png, bytes.as_ref().clone())),
                    );
                }
                if let Some(bytes) = new_png {
                    cache.insert(
                        (artifact.path.clone(), true),
                        Arc::new(Image::from_bytes(ImageFormat::Png, bytes.as_ref().clone())),
                    );
                }
            }
        }
        self.image_cache = cache;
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
        self.preview_generation = self.preview_generation.wrapping_add(1);
        self.preview_loading = false;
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
                self.rebuild_image_cache(&summary.artifacts);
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

        let selected_world = context.worlds.get(selected_world_idx);
        let world_id = selected_world.map(|w| w.id.clone()).unwrap_or_default();
        let world_name = selected_world
            .map(|w| w.name.clone())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| world_id.clone());

        let form = BuildForm {
            song_id: default_song_id,
            display_name,
            world_id,
            world_name,
            include_shader: has_shader,
            shader_bg_name: default_bg_name,
        };
        window.focus(&self.focus);
        self.build_modal = Some(BuildModal::new(context, form));
        self.schedule_build_preview(cx);
        cx.notify();
    }

    pub(super) fn schedule_build_preview(&mut self, cx: &mut Context<Self>) {
        let Some(chart) = &self.chart else {
            return;
        };
        let Some(modal) = &self.build_modal else {
            return;
        };
        if !matches!(modal.phase, BuildPhase::Configure) {
            return;
        }
        let validation = self.validate_build_form(modal, cx);
        if validation.error.is_some() {
            if let Some(modal) = &mut self.build_modal {
                modal.preview_generation = modal.preview_generation.wrapping_add(1);
                modal.preview_loading = false;
                modal.preview_error = None;
            }
            return;
        }

        let shader_text = self.shader_editor.read(cx).text().to_owned();
        let request = self.build_request_from_validation(chart, modal, validation, shader_text);
        let generation = {
            let modal = self.build_modal.as_mut().unwrap();
            modal.preview_generation = modal.preview_generation.wrapping_add(1);
            modal.preview_loading = true;
            modal.preview_error = None;
            modal.preview_generation
        };

        cx.spawn(async move |editor, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { preview_build(request) })
                .await;

            let _ = editor.update(cx, |editor, cx| {
                let Some(modal) = &mut editor.build_modal else {
                    return;
                };
                if !matches!(modal.phase, BuildPhase::Configure)
                    || modal.preview_generation != generation
                {
                    return;
                }
                modal.preview_loading = false;
                match result {
                    Ok(artifacts) => {
                        modal.rebuild_image_cache(&artifacts);
                        modal.preview_artifacts = artifacts;
                        modal.preview_error = None;
                    }
                    Err(err) => {
                        modal.preview_error = Some(err.into());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn build_request_from_validation(
        &self,
        chart: &crate::chart::Chart,
        modal: &BuildModal,
        validation: FormValidation,
        shader_text: String,
    ) -> BuildRequest {
        BuildRequest {
            repo_root: modal.context.repo_root.clone(),
            song_id: validation.song_id,
            display_name: validation.display_name,
            world_id: validation.world_id,
            chart_source: chart.source.clone(),
            artist: self.project_meta.artist.clone(),
            embedded_audio: self.project_audio.clone(),
            embedded_cover: self.project_cover.clone(),
            cover_source: None,
            custom_shader: (!shader_text.trim().is_empty()).then_some(shader_text),
            include_shader: modal.form.include_shader,
            shader_bg_name: validation.shader_bg_name,
            rebuild_all_audio: false,
        }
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
        let request = self.build_request_from_validation(chart, modal, validation, shader_text);

        if let Some(modal) = &mut self.build_modal {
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
        let song_id = modal.form.song_id.trim().to_owned();
        let display_name = modal.form.display_name.trim().to_owned();
        let shader_bg_name = modal.form.shader_bg_name.trim().to_owned();
        let world_id = modal.form.world_id.trim().to_owned();

        let module_path = format!("adrb_scripts.lib.charts.{song_id}");
        let is_update = modal.context.is_module_registered(&module_path);

        let has_audio =
            self.project_audio.is_some() || modal.context.song_ogg_path_for_id(&song_id).is_some();
        let has_cover =
            self.project_cover.is_some() || modal.context.cover_path_for_id(&song_id).is_some();

        let shader_text = self.shader_editor.read(cx).text().to_owned();
        let has_shader_code = !shader_text.trim().is_empty();
        let mut error = None;

        if !is_valid_identifier(&song_id) {
            error = Some("曲目 ID 须以小写字母开头，仅含小写字母、数字和下划线".to_owned());
        } else if display_name.is_empty() {
            error = Some("显示曲名不能为空".to_owned());
        } else if world_id.is_empty() {
            error = Some("请选择目标世界".to_owned());
        } else if !is_update && modal.context.total_registered_charts >= 15 {
            error = Some("游戏曲目槽位已达上限（15 首），仅支持覆盖已有曲目".to_owned());
        } else if !has_audio {
            error = Some(format!(
                "工程未嵌入音频且仓库缺少 assets/songs/{song_id}.ogg"
            ));
        } else if !has_cover {
            error = Some(format!(
                "缺少工程内嵌封面且仓库未找到 song_cover/{song_id}.png，请在工程信息中添加封面"
            ));
        } else if has_shader_code && modal.form.include_shader {
            if let ShaderCompileStatus::Error(err) = &self.shader_status {
                error = Some(format!("自定义背景着色器存在编译错误：{err}"));
            } else if find_background_entry(&shader_text).is_none() {
                error = Some("自定义背景着色器缺少 drawBackground_<名称> 入口函数".to_owned());
            } else if !is_valid_identifier(&shader_bg_name) {
                error = Some(
                    "背景着色器标识须以小写字母开头，只含小写字母、数字和下划线".to_owned(),
                );
            }
        }

        FormValidation {
            song_id,
            display_name,
            shader_bg_name,
            world_id,
            is_update,
            error,
        }
    }

    pub(super) fn build_modal_overlay(
        &self,
        viewport: Size<Pixels>,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let modal = self.build_modal.as_ref()?;
        if self.is_reloading() {
            return None;
        }

        let panel = match &modal.phase {
            BuildPhase::Configure => self.render_build_config_panel(modal, viewport, cx),
            BuildPhase::Running | BuildPhase::Succeeded(_) | BuildPhase::Failed { .. } => {
                self.render_build_progress_panel(modal, viewport, cx)
            }
        };

        let can_close_backdrop = matches!(modal.phase, BuildPhase::Configure);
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
                .child(panel),
        )
    }

    fn render_build_config_panel(
        &self,
        modal: &BuildModal,
        viewport: Size<Pixels>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let vw = f32::from(viewport.width);
        let vh = f32::from(viewport.height);
        let panel_w = (vw * 0.68)
            .clamp(scaled(760.0), scaled(1360.0))
            .min((vw - scaled(40.0)).max(scaled(560.0)));
        let panel_h = (vh * 0.80)
            .clamp(scaled(520.0), scaled(960.0))
            .min((vh - scaled(40.0)).max(scaled(400.0)));
        let diff_max_h = (panel_h * 0.48).clamp(scaled(240.0), scaled(480.0));

        let validation = self.validate_build_form(modal, cx);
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
            .flex_shrink_0()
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

        let info_cell = |label: &'static str, value: &str, mono: bool| {
            let text = if value.trim().is_empty() { "—" } else { value.trim() };
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(ui(4.0))
                .child(section_label(label))
                .child(
                    div()
                        .truncate()
                        .when(mono, |el| el.font_family(theme::MONO))
                        .text_size(ui(13.0))
                        .text_color(rgb(theme::BRIGHT))
                        .child(text.to_owned()),
                )
        };

        let info_row = div()
            .flex_shrink_0()
            .flex()
            .gap(ui(16.0))
            .child(info_cell("曲目模块 ID（英文标识）", &modal.form.song_id, true))
            .child(info_cell("显示曲名", &modal.form.display_name, false))
            .child(info_cell("世界", &modal.form.world_name, false));

        let can_start = validation.error.is_none();
        let artifacts_section = {
            let (added_cnt, modified_cnt, removed_cnt, unchanged_cnt) =
                artifact_status_counts(&modal.preview_artifacts);
            let title = if validation.error.is_none() && !modal.preview_artifacts.is_empty() {
                format!("构建产物 ({})", modal.preview_artifacts.len())
            } else {
                "构建产物".to_owned()
            };

            let section_header = div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_between()
                .gap(ui(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(ui(8.0))
                        .child(section_label(title))
                        .when(modal.preview_loading, |left| {
                            left.child(
                                div()
                                    .font_family(theme::MONO)
                                    .text_size(ui(10.0))
                                    .text_color(rgb(theme::BLUE_TEXT))
                                    .child("计算中…"),
                            )
                        }),
                )
                .when(
                    validation.error.is_none() && !modal.preview_artifacts.is_empty(),
                    |header| {
                        header.child(
                            div()
                                .flex()
                                .flex_shrink_0()
                                .items_center()
                                .gap(ui(6.0))
                                .font_family(theme::MONO)
                                .when(added_cnt > 0, |bar| {
                                    bar.child(count_chip(format!("+{added_cnt}"), theme::GREEN))
                                })
                                .when(modified_cnt > 0, |bar| {
                                    bar.child(count_chip(
                                        format!("~{modified_cnt}"),
                                        theme::BLUE_TEXT,
                                    ))
                                })
                                .when(removed_cnt > 0, |bar| {
                                    bar.child(count_chip(format!("-{removed_cnt}"), theme::ERROR))
                                })
                                .when(unchanged_cnt > 0, |bar| {
                                    bar.child(count_chip(
                                        format!("{unchanged_cnt} 未改动"),
                                        theme::MUTED,
                                    ))
                                }),
                        )
                    },
                );

            let preview_body: AnyElement = if let Some(err) = &validation.error {
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .p(ui(16.0))
                    .child(
                        div()
                            .text_size(ui(11.5))
                            .text_color(rgb(theme::MUTED))
                            .child(format!("无法生成产物预览：{err}")),
                    )
                    .into_any_element()
            } else if let Some(err) = &modal.preview_error {
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .p(ui(16.0))
                    .child(
                        div()
                            .text_size(ui(11.5))
                            .text_color(rgb(theme::ERROR))
                            .child(format!("产物预演失败：{err}")),
                    )
                    .into_any_element()
            } else if modal.preview_loading && modal.preview_artifacts.is_empty() {
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .p(ui(16.0))
                    .child(
                        div()
                            .text_size(ui(11.5))
                            .text_color(rgb(theme::MUTED))
                            .child("正在分析构建产物与文件差异…"),
                    )
                    .into_any_element()
            } else {
                render_artifacts_list(
                    "preview",
                    &modal.preview_artifacts,
                    &modal.preview_expanded,
                    &modal.preview_scroll,
                    None,
                    px(diff_max_h),
                    &modal.image_cache,
                    |editor, path| {
                        if let Some(modal) = &mut editor.build_modal
                            && !modal.preview_expanded.remove(path)
                        {
                            modal.preview_expanded.insert(path.to_owned());
                        }
                    },
                    cx,
                )
                .into_any_element()
            };

            div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .gap(ui(6.0))
                .child(section_header)
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .relative()
                        .rounded(px(theme::RADIUS))
                        .border_1()
                        .border_color(rgb(BORDER_SOFT))
                        .bg(rgb(SURFACE_DARK))
                        .overflow_hidden()
                        .child(
                            div()
                                .absolute()
                                .inset_0()
                                .flex()
                                .flex_col()
                                .child(preview_body),
                        ),
                )
        };

        let body = div()
            .flex()
            .flex_1()
            .min_h_0()
            .flex_col()
            .gap(ui(14.0))
            .px(ui(18.0))
            .py(ui(14.0))
            .child(info_row)
            .child(artifacts_section);

        let footer = div()
            .flex()
            .flex_shrink_0()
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
                    .text_color(rgb(theme::ERROR))
                    .when_some(validation.error, |row, err| row.child(err)),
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
            .w(px(panel_w))
            .h(px(panel_h))
            .max_w_full()
            .max_h_full()
            .flex()
            .flex_col()
            .rounded(px(scaled(8.0)))
            .border_1()
            .border_color(rgb(theme::DIVIDER))
            .bg(rgb(theme::CARD))
            .shadow_lg()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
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

    fn render_build_progress_panel(
        &self,
        modal: &BuildModal,
        viewport: Size<Pixels>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let vw = f32::from(viewport.width);
        let vh = f32::from(viewport.height);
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
        let song_id = modal.form.song_id.clone();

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
        let max_stream = (vh - scaled(410.0)).max(scaled(140.0));
        let stream_height_px = if show_artifacts {
            if modal.log_expanded {
                (vh * 0.52)
                    .clamp(scaled(380.0), scaled(680.0))
                    .min(max_stream)
            } else {
                (vh * 0.36)
                    .clamp(scaled(260.0), scaled(480.0))
                    .min(max_stream)
            }
        } else if modal.log_expanded {
            (vh * 0.30)
                .clamp(scaled(180.0), scaled(400.0))
                .min(max_stream)
        } else {
            (vh * 0.16)
                .clamp(scaled(108.0), scaled(220.0))
                .min(max_stream)
        };
        let stream_height = px(stream_height_px);
        let diff_max_h = (stream_height_px * 0.72).clamp(scaled(200.0), scaled(440.0));

        let header_left = if let Some(summary) = succeeded_summary {
            let (added_cnt, modified_cnt, removed_cnt, unchanged_cnt) =
                artifact_status_counts(&summary.artifacts);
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
                .filter(|a| a.status != ArtifactStatus::Unchanged && is_artifact_expandable(a))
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
            render_artifacts_list(
                "result",
                &summary.artifacts,
                &modal.expanded_artifacts,
                &modal.artifact_scroll,
                Some(stream_height),
                px(diff_max_h),
                &modal.image_cache,
                |editor, path| {
                    if let Some(modal) = &mut editor.build_modal
                        && !modal.expanded_artifacts.remove(path)
                    {
                        modal.expanded_artifacts.insert(path.to_owned());
                    }
                },
                cx,
            )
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
                                    if let Ok(ctx) = inspect_repo_for_project(&modal.context.repo_root) {
                                        modal.context = ctx;
                                    }
                                    modal.phase = BuildPhase::Configure;
                                    editor.schedule_build_preview(cx);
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
                                    editor.schedule_build_preview(cx);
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

        let panel_width = if is_ok {
            (vw * 0.72)
                .clamp(scaled(760.0), scaled(1360.0))
                .min((vw - scaled(40.0)).max(scaled(600.0)))
        } else {
            (vw * 0.52)
                .clamp(scaled(640.0), scaled(960.0))
                .min((vw - scaled(40.0)).max(scaled(560.0)))
        };
        div()
            .id("build-progress-panel")
            .w(px(panel_width))
            .max_w_full()
            .max_h_full()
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

fn section_label(label: impl Into<SharedString>) -> Div {
    div()
        .text_size(ui(11.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(theme::MUTED))
        .child(label.into())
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

fn artifact_status_counts(artifacts: &[BuildArtifact]) -> (usize, usize, usize, usize) {
    let mut added = 0usize;
    let mut modified = 0usize;
    let mut removed = 0usize;
    let mut unchanged = 0usize;
    for artifact in artifacts {
        match artifact.status {
            ArtifactStatus::Added => added += 1,
            ArtifactStatus::Modified => modified += 1,
            ArtifactStatus::Removed => removed += 1,
            ArtifactStatus::Unchanged => unchanged += 1,
        }
    }
    (added, modified, removed, unchanged)
}

fn is_artifact_expandable(artifact: &BuildArtifact) -> bool {
    !matches!(artifact.category, "恢复音轨" | "原曲音频")
}

fn render_artifacts_list(
    id_prefix: &'static str,
    artifacts: &[BuildArtifact],
    expanded_set: &BTreeSet<String>,
    scroll: &ScrollHandle,
    height: Option<Pixels>,
    diff_max_h: Pixels,
    image_cache: &HashMap<(String, bool), Arc<Image>>,
    on_toggle: fn(&mut Editor, &str),
    cx: &mut Context<Editor>,
) -> Stateful<Div> {
    let list = div()
        .id((id_prefix, 0usize))
        .track_scroll(scroll)
        .when_some(height, |list, h| list.h(h))
        .when(height.is_none(), |list| list.flex_1().min_h_0())
        .overflow_y_scroll();

    if artifacts.is_empty() {
        return list.child(
            div()
                .w_full()
                .p(ui(8.0))
                .child(
                    div()
                        .px(ui(10.0))
                        .py(ui(16.0))
                        .text_size(ui(11.5))
                        .text_color(rgb(theme::MUTED))
                        .child("本次构建未产生文件产物"),
                ),
        );
    }

    let mut items = div()
        .w_full()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(px(8.0))
        .p(px(8.0));

    for (idx, artifact) in artifacts.iter().enumerate() {
        let expandable = is_artifact_expandable(artifact);
        let expanded = expandable && expanded_set.contains(&artifact.path);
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
                    .text_size(ui(10.0))
                    .line_height(px(16.0));
                if *added_lines > 0 {
                    row = row.child(div().text_color(rgb(theme::GREEN)).child(format!("+{added_lines}")));
                }
                if *removed_lines > 0 {
                    row = row.child(div().text_color(rgb(DIFF_DEL_FG)).child(format!("-{removed_lines}")));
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
                    .line_height(px(16.0))
                    .text_color(rgb(MUTED_DIM))
                    .child(format!("无改动 · {total_lines} 行 · {size_txt}"))
            }
            ArtifactDetail::Binary {
                old_size,
                new_size,
                old_dimensions,
                new_dimensions,
                planned_note,
                ..
            } => {
                let size_text = if planned_note.is_some() {
                    match old_size {
                        Some(old) => format!("{} → 待编码", format_bytes(*old)),
                        None => "待编码".to_owned(),
                    }
                } else {
                    match (old_size, new_size) {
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
                    }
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
                    .line_height(px(16.0))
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
            .id((id_prefix, idx + 1))
            .h(px(ARTIFACT_HEADER_H))
            .flex()
            .items_center()
            .justify_between()
            .gap(ui(8.0))
            .px(px(10.0))
            .when(expandable, |row| {
                row.cursor_pointer()
                    .hover(|s| s.bg(rgb(theme::HOVER)))
                    .on_click(cx.listener(move |editor, _, _, cx| {
                        on_toggle(editor, &toggle_path);
                        cx.notify();
                    }))
            })
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(ui(6.0))
                    .child(if expandable {
                        icon("chevron-down", 10.5, theme::MUTED)
                            .when(!expanded, |chevron| {
                                chevron.with_transformation(Transformation::rotate(radians(
                                    -FRAC_PI_2,
                                )))
                            })
                            .into_any_element()
                    } else {
                        div().flex_shrink_0().w(ui(10.5)).into_any_element()
                    })
                    .child(
                        div()
                            .flex_shrink_0()
                            .h(px(18.0))
                            .px(px(6.0))
                            .flex()
                            .items_center()
                            .rounded(ui(3.0))
                            .bg(tone(status_color, 0.16))
                            .text_size(ui(9.5))
                            .line_height(px(12.0))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(status_color))
                            .child(status_label),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .h(px(18.0))
                            .px(px(6.0))
                            .flex()
                            .items_center()
                            .rounded(ui(3.0))
                            .bg(rgb(0x191920))
                            .text_size(ui(9.5))
                            .line_height(px(12.0))
                            .text_color(rgb(theme::MUTED))
                            .child(artifact.category),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .overflow_hidden()
                            .font_family(theme::MONO)
                            .text_size(ui(10.5))
                            .line_height(px(16.0))
                            .when(!dir_part.is_empty(), |p| {
                                p.child(div().min_w_0().truncate().text_color(rgb(MUTED_DIM)).child(dir_part))
                            })
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .whitespace_nowrap()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(theme::BRIGHT))
                                    .child(file_part),
                            ),
                    ),
            )
            .child(right_summary);

        let card = div()
            .flex_shrink_0()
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
                        .child(render_artifact_detail(
                            id_prefix,
                            idx,
                            artifact,
                            diff_max_h,
                            image_cache,
                        )),
                )
            });

        items = items.child(card);
    }

    list.child(items)
}

fn render_artifact_detail(
    id_prefix: &'static str,
    idx: usize,
    artifact: &BuildArtifact,
    diff_max_h: Pixels,
    image_cache: &HashMap<(String, bool), Arc<Image>>,
) -> Div {
    match &artifact.detail {
        ArtifactDetail::TextDiff {
            lines, total_lines, ..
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
            let total_rows = lines.len();
            let content_h = (total_rows as f32 * DIFF_ROW_H + 8.0).min(f32::from(diff_max_h));
            let scrollable = total_rows as f32 * DIFF_ROW_H + 8.0 > f32::from(diff_max_h);
            let lines_arc = Arc::clone(lines);
            let hunk_bg = rgb(lerp_rgb(theme::CANVAS, theme::BLUE, 0.14));
            let added_bg = rgb(lerp_rgb(theme::CANVAS, theme::GREEN, 0.12));
            let removed_bg = rgb(lerp_rgb(theme::CANVAS, theme::ORB_RED, 0.22));
            let context_bg = rgb(theme::CANVAS);

            let list = uniform_list((id_prefix, 10_000 + idx), total_rows, move |range, _, _| {
                range
                    .map(|row_idx| {
                        let line = &lines_arc[row_idx];
                        let (bg, fg, prefix) = match line.kind {
                            DiffLineKind::Hunk => (hunk_bg, theme::BLUE_TEXT, "@"),
                            DiffLineKind::Added => (added_bg, theme::GREEN, "+"),
                            DiffLineKind::Removed => (removed_bg, DIFF_DEL_FG, "-"),
                            DiffLineKind::Context => (context_bg, theme::TEXT, " "),
                        };
                        if line.kind == DiffLineKind::Hunk {
                            div()
                                .flex_shrink_0()
                                .h(px(DIFF_ROW_H))
                                .min_w_full()
                                .flex()
                                .items_center()
                                .whitespace_nowrap()
                                .px(px(10.0))
                                .bg(bg)
                                .text_color(rgb(fg))
                                .child(line.text.clone())
                        } else {
                            let old_no = line
                                .old_line
                                .map_or_else(|| "    ".to_owned(), |n| format!("{n:>4}"));
                            let new_no = line
                                .new_line
                                .map_or_else(|| "    ".to_owned(), |n| format!("{n:>4}"));
                            div()
                                .flex_shrink_0()
                                .h(px(DIFF_ROW_H))
                                .min_w_full()
                                .whitespace_nowrap()
                                .flex()
                                .items_center()
                                .px(px(8.0))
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
                        }
                    })
                    .collect()
            })
            .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
            .h(px(content_h))
            .w_full()
            .py(px(4.0))
            .font_family(theme::MONO)
            .text_size(ui(10.0))
            .line_height(px(DIFF_ROW_H));

            div()
                .when(scrollable, |container| {
                    container.on_scroll_wheel(|_, _, cx| cx.stop_propagation())
                })
                .child(list)
        }
        ArtifactDetail::TextPreview { total_lines, lines } => {
            let size_label = artifact
                .new_size
                .map(format_bytes)
                .unwrap_or_else(|| "0 B".to_owned());
            let total_rows = lines.len();
            let preview_max_h = (f32::from(diff_max_h) * 0.75).max(scaled(180.0));
            let content_h = (total_rows as f32 * DIFF_ROW_H + 8.0).min(preview_max_h);
            let scrollable = total_rows as f32 * DIFF_ROW_H + 8.0 > preview_max_h;
            let lines_arc = Arc::clone(lines);

            let list = uniform_list((id_prefix, 20_000 + idx), total_rows, move |range, _, _| {
                range
                    .map(|row_idx| {
                        let line = &lines_arc[row_idx];
                        div()
                            .flex_shrink_0()
                            .h(px(DIFF_ROW_H))
                            .min_w_full()
                            .whitespace_nowrap()
                            .flex()
                            .items_center()
                            .px(px(8.0))
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .w(ui(36.0))
                                    .text_color(rgb(MUTED_DIM))
                                    .child(format!("{:>4}", row_idx + 1)),
                            )
                            .child(div().text_color(rgb(theme::TEXT)).child(line.clone()))
                    })
                    .collect()
            })
            .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
            .h(px(content_h))
            .w_full()
            .py(px(4.0))
            .font_family(theme::MONO)
            .text_size(ui(10.0))
            .line_height(px(DIFF_ROW_H));

            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex_shrink_0()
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
                .child(
                    div()
                        .when(scrollable, |container| {
                            container.on_scroll_wheel(|_, _, cx| cx.stop_propagation())
                        })
                        .child(list),
                )
        }
        ArtifactDetail::Binary {
            old_size,
            new_size,
            old_sha256,
            new_sha256,
            old_dimensions,
            new_dimensions,
            planned_note,
            media,
        } => {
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

            let is_image = matches!(media, Some(BinaryMedia::Image { .. }));

            let mut container = div()
                .flex()
                .flex_col()
                .font_family(theme::MONO)
                .text_size(ui(10.0))
                .line_height(ui(16.0));

            if !is_image {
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
                    container = container.child(
                        div()
                            .flex_shrink_0()
                            .px(ui(10.0))
                            .py(ui(7.0))
                            .text_size(ui(10.5))
                            .text_color(rgb(theme::MUTED))
                            .child(format!("二进制字节完全一致 · {}", parts.join(" · "))),
                    );
                } else {
                    let delta_note = if let Some(note) = planned_note {
                        Some(format!("@@ {note} @@"))
                    } else {
                        match (*old_size, *new_size) {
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
                        }
                    };

                    container = container
                        .when_some(delta_note, |block, note| {
                            block.child(
                                div()
                                    .flex_shrink_0()
                                    .h(px(DIFF_META_ROW_H))
                                    .flex()
                                    .items_center()
                                    .px(px(10.0))
                                    .bg(rgb(lerp_rgb(theme::CANVAS, theme::BLUE, 0.14)))
                                    .text_color(rgb(theme::BLUE_TEXT))
                                    .child(note),
                            )
                        })
                        .when(old_size.is_some() || old_sha256.is_some(), |block| {
                            block.child(
                                div()
                                    .flex_shrink_0()
                                    .h(px(DIFF_ROW_H))
                                    .flex()
                                    .items_center()
                                    .px(px(10.0))
                                    .bg(rgb(lerp_rgb(theme::CANVAS, theme::ORB_RED, 0.22)))
                                    .text_color(rgb(DIFF_DEL_FG))
                                    .child(format!(
                                        "- 旧: {}",
                                        format_meta(
                                            *old_size,
                                            *old_dimensions,
                                            old_sha256.as_deref()
                                        )
                                    )),
                            )
                        })
                        .when(
                            new_size.is_some() || new_sha256.is_some() || planned_note.is_some(),
                            |block| {
                                let text = if let Some(note) = planned_note {
                                    format!("+ 新: {note}")
                                } else {
                                    format!(
                                        "+ 新: {}",
                                        format_meta(
                                            *new_size,
                                            *new_dimensions,
                                            new_sha256.as_deref()
                                        )
                                    )
                                };
                                block.child(
                                    div()
                                        .flex_shrink_0()
                                        .h(px(DIFF_ROW_H))
                                        .flex()
                                        .items_center()
                                        .px(px(10.0))
                                        .bg(rgb(lerp_rgb(theme::CANVAS, theme::GREEN, 0.12)))
                                        .text_color(rgb(theme::GREEN))
                                        .child(text),
                                )
                            },
                        );
                }
            }

            if let Some(BinaryMedia::Image { .. }) = media {
                let old_img = image_cache.get(&(artifact.path.clone(), false)).cloned();
                let new_img = image_cache.get(&(artifact.path.clone(), true)).cloned();
                let render_image_box = |label: &'static str,
                                        label_color: u32,
                                        meta_text: String,
                                        image_arc: Arc<Image>,
                                        dims: Option<(u32, u32)>,
                                        max_w: f32,
                                        max_h: f32| {
                    let (disp_w, disp_h) = fit_image_size(dims, max_w, max_h);
                    div()
                        .flex()
                        .flex_col()
                        .gap(ui(5.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(ui(6.0))
                                .text_size(ui(10.0))
                                .child(
                                    div()
                                        .px(ui(5.0))
                                        .py(ui(1.0))
                                        .rounded(ui(3.0))
                                        .bg(tone(label_color, 0.16))
                                        .text_color(rgb(label_color))
                                        .child(label),
                                )
                                .when(!meta_text.is_empty(), |row| {
                                    row.child(div().text_color(rgb(theme::MUTED)).child(meta_text))
                                }),
                        )
                        .child(
                            div()
                                .rounded(ui(4.0))
                                .border_1()
                                .border_color(rgb(BORDER_SOFT))
                                .bg(rgb(0x09090c))
                                .p(ui(8.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    img(image_arc)
                                        .w(px(disp_w))
                                        .h(px(disp_h))
                                        .object_fit(ObjectFit::Contain),
                                ),
                        )
                };

                let media_row = match (old_img, new_img) {
                    (Some(old_arc), Some(new_arc)) => Some(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .flex_wrap()
                            .items_start()
                            .gap(ui(14.0))
                            .p(ui(10.0))
                            .child(render_image_box(
                                "旧",
                                theme::ERROR,
                                format_meta(*old_size, *old_dimensions, None),
                                old_arc,
                                *old_dimensions,
                                scaled(240.0),
                                scaled(180.0),
                            ))
                            .child(render_image_box(
                                "新",
                                theme::GREEN,
                                format_meta(*new_size, *new_dimensions, None),
                                new_arc,
                                *new_dimensions,
                                scaled(240.0),
                                scaled(180.0),
                            )),
                    ),
                    (None, Some(new_arc)) => Some(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_start()
                            .p(ui(10.0))
                            .child(render_image_box(
                                if artifact.status == ArtifactStatus::Unchanged {
                                    "当前"
                                } else {
                                    "新"
                                },
                                if artifact.status == ArtifactStatus::Unchanged {
                                    theme::MUTED
                                } else {
                                    theme::GREEN
                                },
                                format_meta(*new_size, *new_dimensions, None),
                                new_arc,
                                *new_dimensions,
                                scaled(320.0),
                                scaled(210.0),
                            )),
                    ),
                    (Some(old_arc), None) => Some(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_start()
                            .p(ui(10.0))
                            .child(render_image_box(
                                "旧",
                                theme::ERROR,
                                format_meta(*old_size, *old_dimensions, None),
                                old_arc,
                                *old_dimensions,
                                scaled(320.0),
                                scaled(210.0),
                            )),
                    ),
                    (None, None) => None,
                };
                if let Some(row) = media_row {
                    container = container.child(row);
                }
            }

            container
        }
    }
}

fn fit_image_size(dims: Option<(u32, u32)>, max_w: f32, max_h: f32) -> (f32, f32) {
    let Some((raw_w, raw_h)) = dims else {
        let side = max_w.min(max_h);
        return (side, side);
    };
    if raw_w == 0 || raw_h == 0 {
        let side = max_w.min(max_h);
        return (side, side);
    }
    let w = scaled(raw_w as f32);
    let h = scaled(raw_h as f32);
    let ratio = (max_w / w).min(max_h / h).min(1.0);
    ((w * ratio).max(scaled(24.0)), (h * ratio).max(scaled(24.0)))
}
