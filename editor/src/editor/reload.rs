use std::{
    cell::Cell,
    f32::consts::{FRAC_PI_2, TAU},
    fs,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    rc::Rc,
    sync::Arc,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use gpui::{
    Bounds, ClipboardItem, Context, Div, FontWeight, Hsla, MouseButton, PathBuilder, Pixels, Point,
    ScrollHandle, SharedString, Stateful, Window, canvas, div, point, prelude::*, px, rgb, size,
};
use serde_json::Value;

use super::Editor;
use crate::theme::{self, path, rect, scaled, tone, ui};

const BIN_NAME: &str = env!("CARGO_BIN_NAME");
#[cfg(target_os = "windows")]
const EXE_NAME: &str = concat!(env!("CARGO_BIN_NAME"), ".exe");

#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

const RELAUNCH_DELAY_SECS: f32 = 1.05;
const VEIL_FADE_IN_SECS: f32 = 0.36;
const MAX_LOG_LINES: usize = 600;

const BG_DARK: u32 = 0x070709;
const SURFACE_DARK: u32 = 0x0f0f12;
const CMD_BG: u32 = 0x121216;
const NODE_IDLE_BG: u32 = 0x111114;
const NODE_ACTIVE_BG: u32 = 0x112035;
const NODE_DONE_BG: u32 = 0x0f241c;
const NODE_ERR_BG: u32 = 0x2a1216;
const BORDER_SOFT: u32 = 0x222226;
const MUTED_DIM: u32 = 0x66666b;

const STAGE_META: [(&str, &str, &str, &str); 4] = [
    ("01", "编译核心", "Rust Release", "编译 Rust 发布版…"),
    ("02", "同步资源", "Shaders & Py", "同步 GLSL 与资源…"),
    ("03", "字节码优化", "compileall", "预编译字节码…"),
    ("04", "替换与重启", "Auto Relaunch", "原子替换与重启…"),
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LogKind {
    Cmd,
    Info,
    Ok,
    Err,
}

#[derive(Clone)]
struct LogLine {
    kind: LogKind,
    text: SharedString,
}

#[derive(Clone)]
pub(super) struct RelaunchHandoff {
    stage_dir: PathBuf,
    staged_exe: PathBuf,
    dest_exe: PathBuf,
}

enum ReloadPhase {
    Running,
    Ready {
        ready_at: Instant,
        handoff: Option<RelaunchHandoff>,
        closing: bool,
    },
    Failed,
}

struct Shockwave {
    radius: f32,
    alpha: f32,
    color: u32,
}

#[derive(Clone, Copy)]
struct OrbParticle {
    angle: f32,
    radius: f32,
    speed: f32,
    size: f32,
    is_red: bool,
    alpha: f32,
}

pub(super) enum ReloadEvent {
    Stage {
        index: usize,
        headline: String,
        command: String,
        progress: f32,
    },
    Command(String),
    Progress(f32),
    Log {
        kind: LogKind,
        text: String,
    },
    Ready(RelaunchHandoff),
    Failed(String),
}

pub(super) struct ReloadState {
    phase: ReloadPhase,
    started_at: Instant,
    elapsed_frozen: Option<Duration>,
    stage_index: usize,
    target_progress: f32,
    display_progress: f32,
    headline: SharedString,
    current_command: SharedString,
    target_label: SharedString,
    logs: Vec<LogLine>,
    log_expanded: bool,
    log_scroll: ScrollHandle,
    copied_at: Option<Instant>,
    veil_t: f32,
    orb_angle: f32,
    merge_t: f32,
    scan_t: f32,
    pulse_t: f32,
    last_anim: Option<Instant>,
    shockwaves: Vec<Shockwave>,
    particles: Vec<OrbParticle>,
    orbit_center: Rc<Cell<Option<Point<Pixels>>>>,
}

impl ReloadState {
    fn new(target_label: String) -> Self {
        let mut particles = Vec::with_capacity(28);
        for i in 0..28 {
            let f = i as f32;
            let angle = (f * 2.399_963_2) % TAU;
            let radius = 0.56 + ((i * 37) % 100) as f32 / 100.0 * 0.42;
            let dir = if i % 3 == 0 { -1.0 } else { 1.0 };
            let speed = (0.16 + ((i * 19) % 100) as f32 / 100.0 * 0.36) * dir;
            let size = 0.8 + ((i * 13) % 10) as f32 * 0.14;
            let alpha = 0.16 + ((i * 29) % 100) as f32 / 100.0 * 0.40;
            particles.push(OrbParticle {
                angle,
                radius,
                speed,
                size,
                is_red: i % 2 == 0,
                alpha,
            });
        }
        Self {
            phase: ReloadPhase::Running,
            started_at: Instant::now(),
            elapsed_frozen: None,
            stage_index: 0,
            target_progress: 2.0,
            display_progress: 0.0,
            headline: "正在重构编辑器核心二进制".into(),
            current_command: format!(
                "cargo build --release --locked --bin {BIN_NAME} --target-dir editor/build"
            )
            .into(),
            target_label: target_label.into(),
            logs: Vec::new(),
            log_expanded: false,
            log_scroll: ScrollHandle::new(),
            copied_at: None,
            veil_t: 0.0,
            orb_angle: 0.0,
            merge_t: 0.0,
            scan_t: 0.0,
            pulse_t: 0.0,
            last_anim: None,
            shockwaves: vec![Shockwave {
                radius: 0.24,
                alpha: 0.72,
                color: theme::ORB_BLUE,
            }],
            particles,
            orbit_center: Rc::new(Cell::new(None)),
        }
    }

    fn push_log(&mut self, kind: LogKind, text: impl Into<SharedString>) {
        if self.logs.len() >= MAX_LOG_LINES {
            self.logs.remove(0);
        }
        self.logs.push(LogLine {
            kind,
            text: text.into(),
        });
        self.log_scroll.scroll_to_bottom();
    }

    fn apply_event(&mut self, event: ReloadEvent) {
        match event {
            ReloadEvent::Stage {
                index,
                headline,
                command,
                progress,
            } => {
                if index != self.stage_index {
                    self.shockwaves.push(Shockwave {
                        radius: 0.24,
                        alpha: 0.75,
                        color: if index % 2 == 1 {
                            theme::ORB_RED
                        } else {
                            theme::ORB_BLUE
                        },
                    });
                }
                self.stage_index = index.min(3);
                self.headline = headline.into();
                self.current_command = command.into();
                self.target_progress = self.target_progress.max(progress);
            }
            ReloadEvent::Command(command) => {
                self.current_command = command.into();
            }
            ReloadEvent::Progress(progress) => {
                self.target_progress = self.target_progress.max(progress.clamp(0.0, 99.0));
            }
            ReloadEvent::Log { kind, text } => {
                self.push_log(kind, text);
            }
            ReloadEvent::Ready(handoff) => {
                self.stage_index = 3;
                self.target_progress = 100.0;
                self.elapsed_frozen = Some(self.started_at.elapsed());
                self.headline = "重载完成，正在无缝重启应用".into();
                self.current_command =
                    format!("Start-Process -FilePath {}", handoff.dest_exe.display()).into();
                self.shockwaves.push(Shockwave {
                    radius: 0.24,
                    alpha: 0.85,
                    color: theme::GREEN,
                });
                self.shockwaves.push(Shockwave {
                    radius: 0.16,
                    alpha: 0.65,
                    color: theme::ORB_BLUE,
                });
                self.phase = ReloadPhase::Ready {
                    ready_at: Instant::now(),
                    handoff: Some(handoff),
                    closing: false,
                };
            }
            ReloadEvent::Failed(reason) => {
                self.elapsed_frozen = Some(self.started_at.elapsed());
                self.headline = "重载中止：执行未通过".into();
                self.push_log(LogKind::Err, format!("[abort] {reason}"));
                self.log_expanded = true;
                self.shockwaves.push(Shockwave {
                    radius: 0.24,
                    alpha: 0.78,
                    color: theme::ERROR,
                });
                self.phase = ReloadPhase::Failed;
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
}

impl Editor {
    pub(super) fn is_reloading(&self) -> bool {
        self.reload.is_some()
    }

    pub(super) fn start_fullscreen_reload(&mut self, cx: &mut Context<Self>) {
        #[cfg(not(target_os = "windows"))]
        {
            self.message = Some("仅支持在 Windows 下执行全屏重载并自动重启".into());
        }

        #[cfg(target_os = "windows")]
        {
            let Some(script) = super::find_release_script() else {
                self.message = Some("未找到 release.cmd，无法重新编译".into());
                cx.notify();
                return;
            };
            let script_root = script
                .parent()
                .unwrap_or_else(|| Path::new("."))
                .to_path_buf();

            self.pause();
            self.drag = None;
            self.message = None;

            let target_label = format!("TARGET: release/{EXE_NAME}");
            self.reload = Some(ReloadState::new(target_label));

            let (tx, rx) = async_channel::unbounded();
            spawn_reload_worker(script_root, tx);

            cx.spawn(async move |editor, cx| {
                while let Ok(event) = rx.recv().await {
                    let keep_going = editor
                        .update(cx, |editor, cx| {
                            let Some(reload) = &mut editor.reload else {
                                return false;
                            };
                            reload.apply_event(event);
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
        }
        cx.notify();
    }

    pub(super) fn advance_reload(&mut self, window: &mut Window) {
        let Some(reload) = &mut self.reload else {
            return;
        };
        let now = Instant::now();
        let dt = reload
            .last_anim
            .replace(now)
            .map_or(0.0, |prev| (now - prev).as_secs_f32());

        reload.veil_t = (reload.veil_t + dt / VEIL_FADE_IN_SECS).min(1.0);
        reload.scan_t = (reload.scan_t + dt / 2.6) % 1.0;
        reload.pulse_t = (reload.pulse_t + dt * 3.8) % TAU;

        let base_speed = match reload.phase {
            ReloadPhase::Running => 1.55,
            ReloadPhase::Ready { .. } => 3.8,
            ReloadPhase::Failed => 0.18,
        };
        reload.orb_angle = (reload.orb_angle + dt * base_speed) % TAU;

        if matches!(reload.phase, ReloadPhase::Ready { .. }) {
            reload.merge_t = (reload.merge_t + dt * 1.4).min(1.0);
        } else {
            reload.merge_t = (reload.merge_t - dt * 2.5).max(0.0);
        }

        let p_speed = if matches!(reload.phase, ReloadPhase::Failed) {
            0.2
        } else {
            1.0
        };
        for p in &mut reload.particles {
            p.angle = (p.angle + dt * p.speed * p_speed).rem_euclid(TAU);
        }

        for sw in &mut reload.shockwaves {
            sw.radius += dt * 0.85;
            sw.alpha -= dt * 0.95;
        }
        reload.shockwaves.retain(|sw| sw.alpha > 0.0);

        let follow = 1.0 - (-10.0 * dt).exp();
        reload.display_progress += (reload.target_progress - reload.display_progress) * follow;

        if let Some(copied_at) = reload.copied_at
            && copied_at.elapsed() >= Duration::from_millis(1400)
        {
            reload.copied_at = None;
        }

        let mut handoff_to_run: Option<RelaunchHandoff> = None;
        if let ReloadPhase::Ready {
            ready_at,
            handoff,
            closing,
        } = &mut reload.phase
        {
            if !*closing && ready_at.elapsed().as_secs_f32() >= RELAUNCH_DELAY_SECS {
                *closing = true;
                handoff_to_run = handoff.take();
            }
        }

        if let Some(handoff) = handoff_to_run {
            #[cfg(target_os = "windows")]
            if let Err(error) = spawn_relaunch_handoff(&handoff) {
                reload.apply_event(ReloadEvent::Failed(format!("启动自动重启进程失败 · {error}")));
                window.request_animation_frame();
                return;
            }
            window.remove_window();
            return;
        }

        window.request_animation_frame();
    }

    pub(super) fn reload_overlay(&self, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        let reload = self.reload.as_ref()?;
        let veil = smoothstep(reload.veil_t);
        let is_error = matches!(reload.phase, ReloadPhase::Failed);
        let is_ready = matches!(reload.phase, ReloadPhase::Ready { .. });

        let accent = if is_error {
            theme::ERROR
        } else if is_ready {
            theme::GREEN
        } else {
            theme::ORB_BLUE
        };

        let elapsed = reload.elapsed().as_secs_f32();
        let mins = (elapsed / 60.0).floor() as u32;
        let secs = elapsed % 60.0;
        let elapsed_str = format!("{mins:02}:{secs:04.1}");
        let pid_str = format!("#{}", std::process::id());

        let stage_code: SharedString = if is_error {
            "HALTED · ERROR".into()
        } else if is_ready {
            "RELOAD READY".into()
        } else {
            format!("STAGE 0{} / 04", reload.stage_index + 1).into()
        };

        let stage_short: SharedString = if is_error {
            "编译校验失败".into()
        } else if is_ready {
            "即将自动重启…".into()
        } else {
            STAGE_META[reload.stage_index].3.into()
        };

        let percent_str = format!("{}", reload.display_progress.round() as i32);
        let log_count_str = format!("{} lines", reload.logs.len());
        let toggle_label = if reload.log_expanded {
            "收起日志 ▴"
        } else {
            "展开日志 ▾"
        };
        let copy_label = if reload.copied_at.is_some() {
            "已复制 ✓"
        } else {
            "复制日志"
        };

        let relaunch_ratio = match reload.phase {
            ReloadPhase::Ready { ready_at, .. } => {
                (ready_at.elapsed().as_secs_f32() / RELAUNCH_DELAY_SECS).clamp(0.0, 1.0)
            }
            _ => 0.0,
        };
        let relaunch_left = ((1.0 - relaunch_ratio) * RELAUNCH_DELAY_SECS).max(0.0);

        // 顶部状态栏
        let pulse_alpha = 0.55 + 0.45 * reload.pulse_t.sin();
        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .px(ui(24.0))
            .pt(ui(18.0))
            .pb(ui(8.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(ui(10.0))
                    .child(
                        div()
                            .size(ui(7.0))
                            .rounded_full()
                            .bg(tone(accent, if is_ready { 1.0 } else { pulse_alpha })),
                    )
                    .child(
                        div()
                            .font_family(theme::MONO)
                            .text_size(ui(11.5))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(theme::BRIGHT))
                            .child("ADRB // HOT RELOAD"),
                    )
                    .child(div().text_color(rgb(theme::DIVIDER)).child("|"))
                    .child(
                        div()
                            .font_family(theme::MONO)
                            .text_size(ui(11.0))
                            .text_color(rgb(theme::MUTED))
                            .child(reload.target_label.clone()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(ui(16.0))
                    .font_family(theme::MONO)
                    .text_size(ui(11.0))
                    .text_color(rgb(theme::MUTED))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(ui(6.0))
                            .child("ELAPSED")
                            .child(
                                div()
                                    .text_color(rgb(theme::BRIGHT))
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(elapsed_str),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(ui(6.0))
                            .child("PID")
                            .child(div().text_color(rgb(theme::TEXT)).child(pid_str)),
                    ),
            );

        // 中央双星轨道 Canvas + 中心遥测读数
        let orbit_snapshot = OrbitalDraw {
            display_progress: reload.display_progress,
            orb_angle: reload.orb_angle,
            merge_t: reload.merge_t,
            is_error,
            is_ready,
            particles: Arc::from(reload.particles.clone()),
            shockwaves: Arc::from(
                reload
                    .shockwaves
                    .iter()
                    .map(|sw| (sw.radius, sw.alpha, sw.color))
                    .collect::<Vec<_>>(),
            ),
        };

        let orbit_center_writer = Rc::clone(&reload.orbit_center);
        let orbital_core = div()
            .relative()
            .size(ui(224.0))
            .flex_shrink_0()
            .child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| {
                        paint_orbital_core(window, bounds, &orbit_snapshot, &orbit_center_writer)
                    },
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
                            .font_family(theme::MONO)
                            .text_size(ui(10.0))
                            .text_color(rgb(accent))
                            .child(stage_code),
                    )
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .mt(ui(2.0))
                            .child(
                                div()
                                    .font_family(theme::MONO)
                                    .text_size(ui(34.0))
                                    .line_height(ui(38.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(theme::BRIGHT))
                                    .child(percent_str),
                            )
                            .child(
                                div()
                                    .font_family(theme::MONO)
                                    .text_size(ui(13.0))
                                    .text_color(rgb(theme::MUTED))
                                    .ml(ui(2.0))
                                    .child("%"),
                            ),
                    )
                    .child(
                        div()
                            .mt(ui(5.0))
                            .text_size(ui(11.0))
                            .text_color(rgb(theme::MUTED))
                            .child(stage_short),
                    ),
            );

        // 主标题 + 实时指令胶囊条
        let headline_block = div()
            .flex()
            .flex_col()
            .items_center()
            .w_full()
            .max_w(ui(620.0))
            .mt(ui(4.0))
            .mb(ui(18.0))
            .child(
                div()
                    .text_size(ui(15.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(theme::BRIGHT))
                    .child(reload.headline.clone()),
            )
            .child(
                div()
                    .mt(ui(8.0))
                    .max_w_full()
                    .flex()
                    .items_center()
                    .gap(ui(8.0))
                    .px(ui(12.0))
                    .py(ui(5.0))
                    .rounded(px(theme::RADIUS))
                    .bg(tone(CMD_BG, 0.92))
                    .border_1()
                    .border_color(rgb(theme::BORDER))
                    .child(
                        div()
                            .font_family(theme::MONO)
                            .text_size(ui(11.0))
                            .text_color(rgb(accent))
                            .flex_shrink_0()
                            .child("❯"),
                    )
                    .child(
                        div()
                            .font_family(theme::MONO)
                            .text_size(ui(11.5))
                            .text_color(rgb(theme::TEXT))
                            .truncate()
                            .min_w_0()
                            .child(reload.current_command.clone()),
                    ),
            );

        // 横排四阶段节点管线
        let completed_ratio = if is_ready {
            1.0
        } else {
            (reload.stage_index as f32 / 3.0).clamp(0.0, 1.0)
        };
        let rail_color = if is_error {
            theme::ERROR
        } else if is_ready {
            theme::GREEN
        } else {
            theme::ORB_BLUE
        };

        let mut stages_row = div().relative().w_full().max_w(ui(580.0)).flex().items_start();
        stages_row = stages_row.child(
            div()
                .absolute()
                .top(ui(14.0))
                .left(ui(72.0))
                .right(ui(72.0))
                .h(px(1.5))
                .bg(rgb(theme::BORDER))
                .child(
                    div()
                        .h_full()
                        .w(gpui::relative(completed_ratio))
                        .bg(rgb(rail_color)),
                ),
        );

        for (idx, (num, title, meta, _)) in STAGE_META.iter().enumerate() {
            let (node_bg, node_border, node_text, title_color, label) =
                if is_error && idx == reload.stage_index {
                    (NODE_ERR_BG, theme::ERROR, theme::ERROR, theme::ERROR, "✕")
                } else if idx < reload.stage_index || is_ready {
                    (NODE_DONE_BG, theme::GREEN, theme::GREEN, theme::BRIGHT, "✓")
                } else if idx == reload.stage_index {
                    (
                        NODE_ACTIVE_BG,
                        theme::ORB_BLUE,
                        theme::BRIGHT,
                        theme::BRIGHT,
                        *num,
                    )
                } else {
                    (NODE_IDLE_BG, theme::BORDER, MUTED_DIM, MUTED_DIM, *num)
                };

            stages_row = stages_row.child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(
                        div()
                            .size(ui(28.0))
                            .rounded_full()
                            .bg(rgb(node_bg))
                            .border_1()
                            .border_color(rgb(node_border))
                            .flex()
                            .items_center()
                            .justify_center()
                            .font_family(theme::MONO)
                            .text_size(ui(10.5))
                            .text_color(rgb(node_text))
                            .child(label),
                    )
                    .child(
                        div()
                            .mt(ui(7.0))
                            .text_size(ui(11.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(title_color))
                            .child(*title),
                    )
                    .child(
                        div()
                            .mt(ui(2.0))
                            .font_family(theme::MONO)
                            .text_size(ui(10.0))
                            .text_color(rgb(MUTED_DIM))
                            .child(*meta),
                    ),
            );
        }

        // 底部实时遥测日志终端
        let log_height = if reload.log_expanded {
            ui(196.0)
        } else {
            ui(108.0)
        };

        let mut log_list = div()
            .id("reload-log-stream")
            .track_scroll(&reload.log_scroll)
            .h(log_height)
            .overflow_y_scroll()
            .px(ui(14.0))
            .py(ui(9.0))
            .font_family(theme::MONO)
            .text_size(ui(11.0))
            .line_height(ui(17.5))
            .flex()
            .flex_col()
            .gap(ui(2.0));

        for line in &reload.logs {
            let color = match line.kind {
                LogKind::Cmd => theme::BLUE_TEXT,
                LogKind::Info => theme::MUTED,
                LogKind::Ok => theme::GREEN,
                LogKind::Err => theme::ERROR,
            };
            log_list = log_list.child(div().text_color(rgb(color)).child(line.text.clone()));
        }

        let scan_t = reload.scan_t;
        let show_scan = matches!(reload.phase, ReloadPhase::Running);
        let mut terminal = div()
            .relative()
            .w_full()
            .rounded(px(scaled(8.0)))
            .bg(tone(SURFACE_DARK, 0.94))
            .border_1()
            .border_color(rgb(theme::BORDER))
            .overflow_hidden()
            .when(show_scan, |term| {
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
                                    tone(theme::ORB_BLUE, 0.65),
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
                    .px(ui(14.0))
                    .py(ui(7.0))
                    .border_b_1()
                    .border_color(rgb(BORDER_SOFT))
                    .font_family(theme::MONO)
                    .text_size(ui(10.5))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(ui(8.0))
                            .text_color(rgb(theme::MUTED))
                            .child(div().text_color(rgb(accent)).child("❯"))
                            .child("LIVE BUILD TELEMETRY")
                            .child(
                                div()
                                    .px(ui(6.0))
                                    .py(ui(1.0))
                                    .rounded(px(4.0))
                                    .bg(rgb(0x1b1b20))
                                    .text_color(rgb(theme::MUTED))
                                    .child(log_count_str),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(ui(12.0))
                            .child(
                                div()
                                    .text_color(rgb(MUTED_DIM))
                                    .child("LOCKED · RELEASE PROFILE"),
                            )
                            .child(
                                div()
                                    .id("reload-toggle-log")
                                    .cursor_pointer()
                                    .text_color(rgb(theme::MUTED))
                                    .hover(|s| s.text_color(rgb(theme::BRIGHT)))
                                    .on_click(cx.listener(|editor, _, _, cx| {
                                        if let Some(reload) = &mut editor.reload {
                                            reload.log_expanded = !reload.log_expanded;
                                            cx.notify();
                                        }
                                    }))
                                    .child(toggle_label),
                            ),
                    ),
            )
            .child(log_list);

        // 失败恢复动作栏
        if is_error {
            terminal = terminal.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(ui(12.0))
                    .px(ui(14.0))
                    .py(ui(9.0))
                    .border_t_1()
                    .border_color(tone(theme::ERROR, 0.30))
                    .bg(tone(theme::ORB_RED, 0.08))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(ui(8.0))
                            .min_w_0()
                            .child(
                                div()
                                    .font_family(theme::MONO)
                                    .text_size(ui(11.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(theme::ERROR))
                                    .flex_shrink_0()
                                    .child("BUILD FAILED"),
                            )
                            .child(
                                div()
                                    .text_size(ui(11.5))
                                    .text_color(rgb(theme::TEXT))
                                    .truncate()
                                    .child("检测到编译或同步错误，已保留当前工作区，未退出应用。"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(ui(8.0))
                            .flex_shrink_0()
                            .child(
                                div()
                                    .id("reload-copy-log")
                                    .px(ui(10.0))
                                    .py(ui(4.0))
                                    .rounded(px(theme::RADIUS))
                                    .bg(rgb(0x1e1e22))
                                    .border_1()
                                    .border_color(rgb(theme::DIVIDER))
                                    .text_size(ui(11.5))
                                    .text_color(rgb(theme::TEXT))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(rgb(0x2a2a30)))
                                    .on_click(cx.listener(|editor, _, _, cx| {
                                        if let Some(reload) = &mut editor.reload {
                                            let text = reload.all_logs_text();
                                            cx.write_to_clipboard(ClipboardItem::new_string(text));
                                            reload.copied_at = Some(Instant::now());
                                            cx.notify();
                                        }
                                    }))
                                    .child(copy_label),
                            )
                            .child(
                                div()
                                    .id("reload-retry")
                                    .px(ui(12.0))
                                    .py(ui(4.0))
                                    .rounded(px(theme::RADIUS))
                                    .bg(rgb(theme::BLUE))
                                    .text_size(ui(11.5))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(theme::WHITE))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(rgb(theme::BLUE_HOVER)))
                                    .on_click(cx.listener(|editor, _, _, cx| {
                                        editor.start_fullscreen_reload(cx);
                                    }))
                                    .child("重试重载"),
                            )
                            .child(
                                div()
                                    .id("reload-dismiss")
                                    .px(ui(10.0))
                                    .py(ui(4.0))
                                    .rounded(px(theme::RADIUS))
                                    .bg(rgb(theme::BORDER))
                                    .text_size(ui(11.5))
                                    .text_color(rgb(theme::BRIGHT))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(rgb(theme::DIVIDER)))
                                    .on_click(cx.listener(|editor, _, _, cx| {
                                        editor.reload = None;
                                        cx.notify();
                                    }))
                                    .child("返回编辑器"),
                            ),
                    ),
            );
        }

        // 底部容器（终端 + 完成自动重启条）
        let mut footer = div()
            .w_full()
            .max_w(ui(720.0))
            .mx_auto()
            .px(ui(24.0))
            .pb(ui(20.0))
            .pt(ui(6.0))
            .flex()
            .flex_col()
            .gap(ui(10.0))
            .flex_shrink_0()
            .child(terminal);

        if is_ready {
            footer = footer.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(ui(12.0))
                    .px(ui(14.0))
                    .py(ui(8.0))
                    .rounded(px(scaled(8.0)))
                    .bg(tone(theme::GREEN, 0.09))
                    .border_1()
                    .border_color(tone(theme::GREEN, 0.35))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(ui(8.0))
                            .text_size(ui(11.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(rgb(theme::GREEN))
                            .child(div().size(ui(7.0)).rounded_full().bg(rgb(theme::GREEN)))
                            .child("新版本已就绪，正在自动重启 ADRB Editor…"),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(ui(8.0))
                            .font_family(theme::MONO)
                            .text_size(ui(11.0))
                            .text_color(rgb(theme::TEXT))
                            .child(
                                div()
                                    .w(ui(104.0))
                                    .h(ui(5.0))
                                    .rounded_full()
                                    .bg(rgb(0x1a2a23))
                                    .overflow_hidden()
                                    .child(
                                        div()
                                            .h_full()
                                            .w(gpui::relative(relaunch_ratio))
                                            .bg(rgb(theme::GREEN)),
                                    ),
                            )
                            .child(format!("{relaunch_left:.1}s")),
                    ),
            );
        }

        // 全屏背景网格 + 径向氛围光 + 四角准星 Canvas
        let bg_accent = accent;
        let orbit_center_reader = Rc::clone(&reload.orbit_center);
        let bg_canvas = canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                paint_backdrop(window, bounds, bg_accent, orbit_center_reader.get())
            },
        )
        .size_full();

        Some(
            div()
                .id("reload-fullscreen-overlay")
                .absolute()
                .inset_0()
                .bg(tone(BG_DARK, 0.97 * veil))
                .opacity(veil)
                .flex()
                .flex_col()
                .overflow_hidden()
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
                .on_scroll_wheel(|_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .child(div().absolute().inset_0().child(bg_canvas))
                .child(header)
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .px(ui(24.0))
                        .pb(ui(168.0))
                        .child(orbital_core)
                        .child(headline_block)
                        .child(stages_row),
                )
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .flex()
                        .justify_center()
                        .child(footer),
                ),
        )
    }
}

struct OrbitalDraw {
    display_progress: f32,
    orb_angle: f32,
    merge_t: f32,
    is_error: bool,
    is_ready: bool,
    particles: Arc<[OrbParticle]>,
    shockwaves: Arc<[(f32, f32, u32)]>,
}

fn paint_backdrop(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    accent: u32,
    orbit_center: Option<Point<Pixels>>,
) {
    let left = f32::from(bounds.origin.x);
    let top = f32::from(bounds.origin.y);
    let width = f32::from(bounds.size.width);
    let height = f32::from(bounds.size.height);
    if width <= 1.0 || height <= 1.0 {
        return;
    }

    // 细密工程网格
    let step = scaled(28.0);
    let grid_color = tone(theme::WHITE, 0.028);
    let mut x = left;
    while x < left + width {
        rect(
            window,
            Bounds {
                origin: point(px(x), px(top)),
                size: size(px(1.0), px(height)),
            },
            0.0,
            grid_color,
        );
        x += step;
    }
    let mut y = top;
    while y < top + height {
        rect(
            window,
            Bounds {
                origin: point(px(left), px(y)),
                size: size(px(width), px(1.0)),
            },
            0.0,
            grid_color,
        );
        y += step;
    }

    // 中心柔和氛围光层（严格对齐进度环真实圆心）
    let glow_center = orbit_center.unwrap_or_else(|| {
        point(px(left + width * 0.5), px(top + height * 0.34))
    });
    let glow_r = scaled(260.0).min(width.min(height) * 0.38);
    for i in (0..6).rev() {
        let frac = (i + 1) as f32 / 6.0;
        let r = glow_r * frac;
        let alpha = 0.018 * (1.12 - frac * 0.78);
        paint_filled_circle(window, glow_center, r, tone(accent, alpha));
    }

    // 四角 HUD 定位准星
    let margin = scaled(16.0);
    let arm = scaled(14.0);
    let corner_color = rgb(theme::DIVIDER).into();
    let corners = [
        (left + margin, top + margin, 1.0_f32, 1.0_f32),
        (left + width - margin, top + margin, -1.0, 1.0),
        (left + margin, top + height - margin, 1.0, -1.0),
        (left + width - margin, top + height - margin, -1.0, -1.0),
    ];
    for (cx0, cy0, dx, dy) in corners {
        let mut builder = PathBuilder::stroke(px(1.2));
        builder.move_to(point(px(cx0 + dx * arm), px(cy0)));
        builder.line_to(point(px(cx0), px(cy0)));
        builder.line_to(point(px(cx0), px(cy0 + dy * arm)));
        path(window, builder, corner_color);
    }
}

fn paint_orbital_core(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    draw: &OrbitalDraw,
    orbit_center: &Cell<Option<Point<Pixels>>>,
) {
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
    orbit_center.set(Some(center));

    let outer_r = half * 0.79;
    let progress_r = half * 0.675;
    let orb_r = half * 0.525 * (1.0 - 0.55 * draw.merge_t * draw.merge_t);

    // 1) 最外圈 60 精密刻度盘
    for i in 0..60 {
        let a = (i as f32 / 60.0) * TAU - FRAC_PI_2;
        let major = i % 15 == 0;
        let mid = i % 5 == 0;
        let len = if major {
            scaled(8.0)
        } else if mid {
            scaled(5.0)
        } else {
            scaled(2.8)
        };
        let r1 = outer_r - len;
        let r2 = outer_r;
        let alpha = if major {
            0.28
        } else if mid {
            0.14
        } else {
            0.06
        };
        let mut tick = PathBuilder::stroke(px(if major { 1.6 } else { 1.0 }));
        tick.move_to(polar(center, r1, a));
        tick.line_to(polar(center, r2, a));
        path(window, tick, tone(theme::WHITE, alpha));
    }

    // 2) 缓慢反旋虚线扫描环
    let scan_r = outer_r + scaled(7.5);
    let scan_color = if draw.is_error {
        tone(theme::ERROR, 0.24)
    } else if draw.is_ready {
        tone(theme::GREEN, 0.28)
    } else {
        tone(theme::BLUE_TRACK, 0.24)
    };
    let scan_offset = -draw.orb_angle * 0.28;
    for i in 0..16 {
        let a0 = scan_offset + (i as f32 / 16.0) * TAU;
        let span = if i % 2 == 0 { 0.14 } else { 0.05 };
        paint_arc(window, center, scan_r, a0, a0 + span, 1.3, scan_color, 6);
    }

    // 3) 进度轨道底环
    paint_arc(
        window,
        center,
        progress_r,
        0.0,
        TAU,
        scaled(3.0),
        tone(theme::WHITE, 0.065),
        72,
    );

    // 4) 进度能量弧（分段色带过渡）
    let pct = (draw.display_progress / 100.0).clamp(0.0, 1.0);
    if pct > 0.002 {
        let segments = ((pct * 64.0).ceil() as usize).max(2);
        let start_a = -FRAC_PI_2;
        let total_span = pct * TAU;
        for i in 0..segments {
            let t0 = i as f32 / segments as f32;
            let t1 = (i + 1) as f32 / segments as f32;
            let mid = (t0 + t1) * 0.5;
            let color = if draw.is_error {
                lerp_rgb(theme::ORB_RED, theme::ERROR, mid)
            } else if draw.is_ready {
                lerp_rgb(theme::ORB_BLUE, theme::GREEN, mid)
            } else if mid < 0.5 {
                lerp_rgb(theme::ORB_RED, theme::BLUE_TRACK, mid * 2.0)
            } else {
                lerp_rgb(theme::BLUE_TRACK, theme::ORB_BLUE, (mid - 0.5) * 2.0)
            };
            let a0 = start_a + t0 * total_span;
            let a1 = start_a + t1 * total_span + 0.012;
            paint_arc(
                window,
                center,
                progress_r,
                a0,
                a1,
                scaled(6.2),
                tone(color, 0.16),
                2,
            );
            paint_arc(
                window,
                center,
                progress_r,
                a0,
                a1,
                scaled(3.2),
                rgb(color).into(),
                2,
            );
        }
    }

    // 5) 内轨虚线圆
    for i in 0..32 {
        let a0 = (i as f32 / 32.0) * TAU;
        paint_arc(
            window,
            center,
            orb_r,
            a0,
            a0 + 0.09,
            1.2,
            tone(theme::WHITE, 0.09),
            3,
        );
    }

    // 6) 微星尘粒子
    for p in draw.particles.iter() {
        let pos = polar(center, p.radius * half * 0.94, p.angle);
        let col = if draw.is_ready {
            tone(theme::GREEN, p.alpha)
        } else if draw.is_error {
            tone(theme::ERROR, p.alpha * 0.7)
        } else if p.is_red {
            tone(theme::ORB_RED, p.alpha)
        } else {
            tone(theme::ORB_BLUE, p.alpha)
        };
        paint_filled_circle(window, pos, scaled(p.size), col);
    }

    // 7) 脉冲冲击波环
    for &(radius_frac, alpha, color) in draw.shockwaves.iter() {
        paint_arc(
            window,
            center,
            radius_frac * half,
            0.0,
            TAU,
            1.6,
            tone(color, alpha.clamp(0.0, 1.0)),
            48,
        );
    }

    // 8) 红蓝双球 + 拖尾 + 高光
    let red_col = if draw.is_ready {
        theme::GREEN
    } else {
        theme::ORB_RED
    };
    let blue_col = if draw.is_error {
        theme::ERROR
    } else {
        theme::ORB_BLUE
    };
    paint_orb_with_trail(window, center, orb_r, draw.orb_angle, red_col);
    paint_orb_with_trail(
        window,
        center,
        orb_r,
        draw.orb_angle + std::f32::consts::PI,
        blue_col,
    );
}

fn paint_orb_with_trail(
    window: &mut Window,
    center: Point<Pixels>,
    orbit_r: f32,
    angle: f32,
    color: u32,
) {
    let steps = 16;
    for i in (1..=steps).rev() {
        let frac = i as f32 / steps as f32;
        let a = angle - frac * 0.72;
        let pos = polar(center, orbit_r, a);
        let r = scaled(4.6) * (1.0 - frac * 0.75);
        paint_filled_circle(window, pos, r, tone(color, (1.0 - frac) * 0.34));
    }
    let pos = polar(center, orbit_r, angle);
    paint_filled_circle(window, pos, scaled(13.5), tone(color, 0.14));
    paint_filled_circle(window, pos, scaled(8.8), tone(color, 0.30));
    paint_filled_circle(window, pos, scaled(5.8), rgb(color).into());
    paint_filled_circle(
        window,
        pos + point(px(-scaled(1.6)), px(-scaled(1.6))),
        scaled(1.9),
        tone(theme::WHITE, 0.72),
    );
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
        let a = start + (end - start) * t;
        builder.line_to(polar(center, radius, a));
    }
    path(window, builder, color);
}

fn paint_filled_circle(window: &mut Window, center: Point<Pixels>, radius: f32, color: Hsla) {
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

fn smoothstep(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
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

// =========================================================================
// 后台重载流水线（与 editor/release.cmd 保持一致的 4 个阶段）
// =========================================================================

#[cfg(target_os = "windows")]
fn spawn_reload_worker(script_root: PathBuf, tx: async_channel::Sender<ReloadEvent>) {
    thread::spawn(move || {
        if let Err(error) = run_reload_pipeline(&script_root, &tx) {
            let _ = tx.send_blocking(ReloadEvent::Failed(error));
        }
    });
}

#[cfg(target_os = "windows")]
fn run_reload_pipeline(
    script_root: &Path,
    tx: &async_channel::Sender<ReloadEvent>,
) -> Result<(), String> {
    use std::os::windows::process::CommandExt;

    let repository = script_root
        .parent()
        .ok_or_else(|| "无法定位项目根目录".to_owned())?
        .to_path_buf();
    let build_dir = script_root.join("build");
    let release_dir = script_root.join("release");
    let staging_root = repository.join(".tmp").join("editor-release");
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let stage = staging_root.join(format!("reload-{}-{unique}", std::process::id()));

    // ---------- 阶段 1：编译核心二进制 ----------
    let cargo_cmd = format!(
        "cargo build --release --locked --bin {BIN_NAME} --target-dir {}",
        build_dir.display()
    );
    let _ = tx.send_blocking(ReloadEvent::Stage {
        index: 0,
        headline: "正在重构编辑器核心二进制".to_owned(),
        command: cargo_cmd.clone(),
        progress: 4.0,
    });
    let _ = tx.send_blocking(ReloadEvent::Log {
        kind: LogKind::Cmd,
        text: format!("$ {cargo_cmd}"),
    });

    let mut child = Command::new("cargo")
        .current_dir(script_root)
        .args([
            "build",
            "--release",
            "--locked",
            "--bin",
            BIN_NAME,
            "--target-dir",
        ])
        .arg(&build_dir)
        .arg("--message-format=json-render-diagnostics")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("无法启动 cargo：{e}"))?;

    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "无法捕获 cargo 标准输出".to_owned())?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "无法捕获 cargo 错误输出".to_owned())?;

    let tx_err = tx.clone();
    let stderr_handle = thread::spawn(move || {
        let mut progress = 6.0_f32;
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            let trimmed = line.trim_end();
            if trimmed.is_empty() {
                continue;
            }
            let lower = trimmed.trim_start();
            let kind = if lower.starts_with("error") {
                LogKind::Err
            } else if lower.starts_with("Finished") {
                progress = 56.0;
                LogKind::Ok
            } else {
                if lower.starts_with("Compiling") || lower.starts_with("Linking") {
                    progress = (progress + 2.5).min(54.0);
                }
                LogKind::Info
            };
            let _ = tx_err.send_blocking(ReloadEvent::Progress(progress));
            let _ = tx_err.send_blocking(ReloadEvent::Log {
                kind,
                text: trimmed.to_owned(),
            });
        }
    });

    let mut executable: Option<PathBuf> = None;
    let mut artifact_progress = 8.0_f32;
    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        let Ok(value) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        match value.get("reason").and_then(Value::as_str) {
            Some("compiler-artifact") => {
                artifact_progress = (artifact_progress + 1.8).min(55.0);
                let _ = tx.send_blocking(ReloadEvent::Progress(artifact_progress));
                if value
                    .pointer("/target/name")
                    .and_then(Value::as_str)
                    .is_some_and(|name| name == BIN_NAME)
                    && let Some(path) = value.get("executable").and_then(Value::as_str)
                {
                    executable = Some(PathBuf::from(path));
                }
            }
            Some("compiler-message") => {
                if let Some(rendered) = value.pointer("/message/rendered").and_then(Value::as_str) {
                    let level = value
                        .pointer("/message/level")
                        .and_then(Value::as_str)
                        .unwrap_or("info");
                    let kind = if level == "error" {
                        LogKind::Err
                    } else {
                        LogKind::Info
                    };
                    for diag_line in rendered.lines() {
                        if !diag_line.trim().is_empty() {
                            let _ = tx.send_blocking(ReloadEvent::Log {
                                kind,
                                text: diag_line.to_owned(),
                            });
                        }
                    }
                }
            }
            _ => {}
        }
    }

    let status = child
        .wait()
        .map_err(|e| format!("等待 cargo 退出失败：{e}"))?;
    let _ = stderr_handle.join();

    if !status.success() {
        return Err(format!(
            "编辑器编译失败（退出码 {}）",
            status.code().unwrap_or(-1)
        ));
    }
    let executable = executable.ok_or_else(|| "编辑器构建完成但未定位到可执行文件".to_owned())?;

    // ---------- 阶段 2：同步着色器与脚本资源 ----------
    let staged_exe = stage.join(EXE_NAME);
    let staged_resources = stage.join("resources");
    let installed_resources = release_dir.join("resources");
    let previous_resources = stage.join("previous-resources");

    let stage_result = (|| -> Result<RelaunchHandoff, String> {
        let _ = tx.send_blocking(ReloadEvent::Stage {
            index: 1,
            headline: "正在同步着色器与脚本资源".to_owned(),
            command: format!(
                "Copy-Item {} -> {}",
                executable.display(),
                staged_exe.display()
            ),
            progress: 58.0,
        });

        fs::create_dir_all(&release_dir).map_err(|e| format!("创建 release 目录失败：{e}"))?;
        fs::create_dir_all(&installed_resources)
            .map_err(|e| format!("创建 resources 目录失败：{e}"))?;
        fs::create_dir_all(&staged_resources)
            .map_err(|e| format!("创建暂存 resources 目录失败：{e}"))?;
        fs::create_dir_all(&previous_resources)
            .map_err(|e| format!("创建回滚目录失败：{e}"))?;

        fs::copy(&executable, &staged_exe)
            .map_err(|e| format!("复制编译产物至暂存区失败：{e}"))?;
        let _ = tx.send_blocking(ReloadEvent::Log {
            kind: LogKind::Info,
            text: format!("[stage] 已复制 {EXE_NAME} 至隔离暂存区"),
        });
        let _ = tx.send_blocking(ReloadEvent::Progress(63.0));

        let static_paths = [
            "editor/extract_stem_waveforms.py",
            "editor/preview.py",
            "editor/preview_atlas.py",
            "editor/preview_runtime.py",
            "tools/convert_chart.py",
            "tools/build_tracks.py",
            "src/rp/shaders/glsl",
            "src/rp/textures/entity/adrb/font_atlas.png",
            "src/rp/textures/entity/adrb/graphics_atlas.png",
        ];
        for (idx, rel) in static_paths.iter().enumerate() {
            let src = repository.join(rel);
            let dst = staged_resources.join(rel);
            let _ = tx.send_blocking(ReloadEvent::Command(format!(
                "Copy-Item {rel} -> stage/resources/{rel}"
            )));
            copy_path_recursive(&src, &dst)?;
            let pct = 63.0 + (idx + 1) as f32 / static_paths.len() as f32 * 9.0;
            let _ = tx.send_blocking(ReloadEvent::Progress(pct));
        }
        let _ = tx.send_blocking(ReloadEvent::Log {
            kind: LogKind::Info,
            text: "[sync]  已同步 GLSL 着色器、图集与编辑器脚本".to_owned(),
        });

        let mod_roots = [
            "src/bp/adrb_scripts/common",
            "src/bp/adrb_scripts/lib",
            "src/bp/adrb_scripts/modules/arcade",
            "src/bp/adrb_scripts/modules/renderer",
        ];
        let mut py_count = 0usize;
        let _ = tx.send_blocking(ReloadEvent::Command(
            "Copy-Item src/bp/adrb_scripts/**/*.py -> stage/resources/src/bp/...".to_owned(),
        ));
        for root in mod_roots {
            let src_dir = repository.join(root);
            if src_dir.is_dir() {
                py_count += copy_python_files(&repository, &src_dir, &staged_resources)?;
            }
        }
        let _ = tx.send_blocking(ReloadEvent::Log {
            kind: LogKind::Ok,
            text: format!("[sync]  已同步 {py_count} 个 Mod 脚本模块"),
        });
        let _ = tx.send_blocking(ReloadEvent::Progress(78.0));

        // ---------- 阶段 3：预编译 Python 字节码 ----------
        let installed_python = installed_resources.join("python").join("python.exe");
        let py_cmd = format!(
            "{} -m compileall -q -j 0 -f editor tools src/bp",
            installed_python.display()
        );
        let _ = tx.send_blocking(ReloadEvent::Stage {
            index: 2,
            headline: "正在预编译 Python 字节码".to_owned(),
            command: py_cmd.clone(),
            progress: 80.0,
        });

        if installed_python.is_file() {
            let _ = tx.send_blocking(ReloadEvent::Log {
                kind: LogKind::Cmd,
                text: format!("$ {py_cmd}"),
            });
            let mut targets = Vec::new();
            for sub in ["editor", "tools", "src/bp"] {
                let p = staged_resources.join(sub);
                if p.exists() {
                    targets.push(p);
                }
            }
            if !targets.is_empty() {
                let output = Command::new(&installed_python)
                    .args(["-m", "compileall", "-q", "-j", "0", "-f"])
                    .args(&targets)
                    .creation_flags(CREATE_NO_WINDOW)
                    .output()
                    .map_err(|e| format!("启动 Python 字节码编译失败：{e}"))?;
                if !output.status.success() {
                    let stderr_text = String::from_utf8_lossy(&output.stderr);
                    return Err(format!("编译脚本字节码失败：{}", stderr_text.trim()));
                }
            }
            let _ = tx.send_blocking(ReloadEvent::Log {
                kind: LogKind::Ok,
                text: "[pyc]   字节码预编译完成 (0 errors)".to_owned(),
            });
        } else {
            let _ = tx.send_blocking(ReloadEvent::Log {
                kind: LogKind::Info,
                text: "[pyc]   未检测到内置 Python 运行时，跳过字节码预编译".to_owned(),
            });
        }
        let _ = tx.send_blocking(ReloadEvent::Progress(90.0));

        // ---------- 阶段 4：原子切换资源并准备自动重启 ----------
        let _ = tx.send_blocking(ReloadEvent::Stage {
            index: 3,
            headline: "正在原子替换并准备自动重启".to_owned(),
            command: "Move-Item stage/resources -> editor/release/resources".to_owned(),
            progress: 92.0,
        });

        let sections = ["editor", "tools", "src"];
        let mut swapped: Vec<&str> = Vec::new();
        let swap_res: Result<(), String> = (|| {
            for section in sections {
                let installed = installed_resources.join(section);
                let previous = previous_resources.join(section);
                let staged = staged_resources.join(section);
                if installed.exists() {
                    fs::rename(&installed, &previous)
                        .map_err(|e| format!("备份旧资源目录 {section} 失败：{e}"))?;
                }
                if staged.exists() {
                    fs::rename(&staged, &installed)
                        .map_err(|e| format!("切换新资源目录 {section} 失败：{e}"))?;
                }
                swapped.push(section);
            }
            Ok(())
        })();

        if let Err(err) = swap_res {
            for section in swapped.into_iter().rev() {
                let installed = installed_resources.join(section);
                let previous = previous_resources.join(section);
                let staged = staged_resources.join(section);
                if installed.exists() {
                    let _ = fs::rename(&installed, &staged);
                }
                if previous.exists() {
                    let _ = fs::rename(&previous, &installed);
                }
            }
            return Err(err);
        }

        let _ = tx.send_blocking(ReloadEvent::Log {
            kind: LogKind::Info,
            text: "[swap]  已原子切换 release/resources (editor / tools / src)".to_owned(),
        });
        let _ = tx.send_blocking(ReloadEvent::Progress(96.0));

        let dest_exe = release_dir.join(EXE_NAME);
        let _ = tx.send_blocking(ReloadEvent::Log {
            kind: LogKind::Ok,
            text: "[ready] 发布包校验通过，即将拉起新进程并退出当前实例".to_owned(),
        });

        Ok(RelaunchHandoff {
            stage_dir: stage.clone(),
            staged_exe,
            dest_exe,
        })
    })();

    match stage_result {
        Ok(handoff) => {
            let _ = tx.send_blocking(ReloadEvent::Ready(handoff));
            Ok(())
        }
        Err(err) => {
            let _ = fs::remove_dir_all(&stage);
            Err(err)
        }
    }
}

#[cfg(target_os = "windows")]
fn spawn_relaunch_handoff(handoff: &RelaunchHandoff) -> Result<(), String> {
    use std::os::windows::process::CommandExt;

    let pid = std::process::id();
    let quote = |path: &Path| format!("'{}'", path.to_string_lossy().replace('\'', "''"));
    let script = format!(
        "Wait-Process -Id {pid} -ErrorAction SilentlyContinue; \
         for ($i = 0; $i -lt 40; $i++) {{ \
             try {{ \
                 [IO.File]::Move({staged}, {dest}, $true); \
                 break; \
             }} catch {{ \
                 Start-Sleep -Milliseconds 75; \
             }} \
         }}; \
         Start-Process -FilePath {dest} -ArgumentList '--register-adofai' -WindowStyle Hidden -Wait -ErrorAction SilentlyContinue; \
         if (Test-Path -LiteralPath {stage}) {{ Remove-Item -LiteralPath {stage} -Recurse -Force -ErrorAction SilentlyContinue }}; \
         Start-Process -FilePath {dest}",
        staged = quote(&handoff.staged_exe),
        dest = quote(&handoff.dest_exe),
        stage = quote(&handoff.stage_dir),
    );

    Command::new("pwsh")
        .args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-Command",
            &script,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[cfg(target_os = "windows")]
fn copy_path_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    if src.is_dir() {
        fs::create_dir_all(dst).map_err(|e| format!("创建目录 {} 失败：{e}", dst.display()))?;
        for entry in fs::read_dir(src).map_err(|e| format!("读取目录 {} 失败：{e}", src.display()))?
        {
            let entry = entry.map_err(|e| format!("遍历目录失败：{e}"))?;
            let path = entry.path();
            let target = dst.join(entry.file_name());
            copy_path_recursive(&path, &target)?;
        }
    } else if src.is_file() {
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("创建目录 {} 失败：{e}", parent.display()))?;
        }
        fs::copy(src, dst).map_err(|e| format!("复制文件 {} 失败：{e}", src.display()))?;
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn copy_python_files(repo: &Path, dir: &Path, staged_resources: &Path) -> Result<usize, String> {
    let mut count = 0;
    for entry in fs::read_dir(dir).map_err(|e| format!("读取目录 {} 失败：{e}", dir.display()))? {
        let entry = entry.map_err(|e| format!("遍历目录失败：{e}"))?;
        let path = entry.path();
        if path.is_dir() {
            count += copy_python_files(repo, &path, staged_resources)?;
        } else if path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("py"))
        {
            let rel = path
                .strip_prefix(repo)
                .map_err(|e| format!("计算相对路径失败：{e}"))?;
            let dst = staged_resources.join(rel);
            if let Some(parent) = dst.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("创建目录 {} 失败：{e}", parent.display()))?;
            }
            fs::copy(&path, &dst).map_err(|e| format!("复制脚本 {} 失败：{e}", path.display()))?;
            count += 1;
        }
    }
    Ok(count)
}
