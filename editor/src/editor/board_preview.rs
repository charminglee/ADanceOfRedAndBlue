use std::{
    collections::VecDeque,
    sync::Arc,
    time::{Duration, Instant},
};

use gpui::{
    App, Bounds, Context, FontWeight, Pixels, RenderImage, SharedString, TextRun, Window, font,
    point, px, rgb, size,
};

use super::{Editor, Job, Surface, ViewportMode};
use crate::{
    preview::{FrameView, Preview, StreamFrameRequest, StreamPlayback, TilePose, ViewCamera},
    theme,
};

const MAX_PREVIEW_HALF_HEIGHT: u32 = 540;
const PERF_WINDOW: Duration = Duration::from_secs(1);
const PERF_IDLE_TIMEOUT: Duration = Duration::from_millis(700);
const PERF_REFRESH_INTERVAL: Duration = Duration::from_millis(120);
const PERF_MIN_SPAN: Duration = Duration::from_millis(16);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct PerfSnapshot {
    pub fps: Option<f32>,
    pub frame_ms: Option<f32>,
}

#[derive(Default)]
pub(super) struct PerfStats {
    samples: VecDeque<Instant>,
    last_frame_ms: Option<f32>,
    last_refresh_at: Option<Instant>,
    cached: PerfSnapshot,
}

impl PerfStats {
    pub fn reset(&mut self) {
        self.samples.clear();
        self.last_frame_ms = None;
        self.last_refresh_at = None;
        self.cached = PerfSnapshot::default();
    }

    pub fn record(&mut self, now: Instant, render_time: Duration) {
        self.last_frame_ms = Some(render_time.as_secs_f32() * 1000.0);
        if self
            .samples
            .back()
            .is_some_and(|&prev| now.saturating_duration_since(prev) > PERF_IDLE_TIMEOUT)
        {
            self.samples.clear();
            self.last_refresh_at = None;
        }
        self.samples.push_back(now);
        while self
            .samples
            .front()
            .is_some_and(|&oldest| now.saturating_duration_since(oldest) > PERF_WINDOW)
        {
            self.samples.pop_front();
        }
        let should_refresh = self.cached.fps.is_none()
            || self
                .last_refresh_at
                .is_none_or(|last| now.saturating_duration_since(last) >= PERF_REFRESH_INTERVAL);
        if should_refresh {
            self.refresh(now);
        }
    }

    fn refresh(&mut self, now: Instant) {
        if self.samples.len() >= 2
            && let (Some(&oldest), Some(&newest)) = (self.samples.front(), self.samples.back())
        {
            let span = newest.saturating_duration_since(oldest);
            if span >= PERF_MIN_SPAN {
                let fps = ((self.samples.len() - 1) as f64 / span.as_secs_f64()) as f32;
                self.cached = PerfSnapshot {
                    fps: Some(fps),
                    frame_ms: Some(1000.0 / fps),
                };
                self.last_refresh_at = Some(now);
                return;
            }
        }
        self.cached.frame_ms = self.last_frame_ms;
    }

    pub fn expire_if_idle(&mut self, now: Instant, pending: bool) -> bool {
        if pending {
            return false;
        }
        let stale = self
            .samples
            .back()
            .is_some_and(|&last| now.saturating_duration_since(last) >= PERF_IDLE_TIMEOUT);
        if !stale {
            return false;
        }
        self.samples.clear();
        self.last_refresh_at = None;
        let changed = self.cached.fps.is_some();
        self.cached = PerfSnapshot {
            fps: None,
            frame_ms: self.last_frame_ms,
        };
        changed
    }

    pub fn idle_wait(&self, now: Instant) -> Option<Duration> {
        if self.cached.fps.is_none() && self.samples.len() < 2 {
            return None;
        }
        let &last = self.samples.back()?;
        let elapsed = now.saturating_duration_since(last);
        Some(
            PERF_IDLE_TIMEOUT
                .saturating_sub(elapsed)
                .max(Duration::from_millis(50)),
        )
    }

    pub fn snapshot(&self) -> PerfSnapshot {
        self.cached
    }
}

pub(super) struct BoardPreview {
    pub renderer: Preview,
    pub startup: Option<Result<(), SharedString>>,
    pub image: Option<Arc<RenderImage>>,
    pub camera: Option<ViewCamera>,
    pub tiles: Arc<[TilePose]>,
    pub countdown_stage: u8,
    pub error: Option<SharedString>,
    pub perf: PerfStats,
    last_view: Option<FrameView>,
    generation: u64,
    run: u64,
    shader_revision: u64,
    inputs: Vec<(f64, &'static str, &'static str)>,
}

impl BoardPreview {
    pub fn new(window: &mut Window, cx: &mut Context<Editor>) -> Self {
        let (renderer, startup, stream_rx) = Preview::start();
        cx.spawn(async move |editor, cx| {
            let result = startup
                .recv()
                .await
                .unwrap_or_else(|_| Err("模组预览已退出".into()));
            let _ = editor.update(cx, |editor, cx| {
                let ok = result.is_ok();
                editor.preview.startup =
                    Some(result.map_err(|error| format!("模组着色器载入失败 · {error}").into()));
                if ok && !editor.shader_editor.read(cx).text().trim().is_empty() {
                    editor.compile_shader_now(cx);
                }
                cx.notify();
            });
        })
        .detach();
        let weak_editor = cx.weak_entity();
        window
            .spawn(cx, async move |cx| {
                while let Some(batch) = stream_rx.recv_batch().await {
                    let update_ok = cx.update(|window, app| {
                        weak_editor
                            .update(app, |editor, cx| {
                                let preview = &mut editor.preview;
                                let mut updated = false;
                                for (sample_gen, sample) in batch.samples {
                                    if preview.generation == sample_gen {
                                        preview.perf.record(sample.completed_at, sample.render_time);
                                        updated = true;
                                    }
                                }
                                if let Some(latest) = batch.latest
                                    && preview.generation == latest.generation
                                {
                                    updated = true;
                                    match latest.result {
                                        Ok(output) => {
                                            if let Some(old) = preview.image.replace(output.image) {
                                                let _ = window.drop_image(old);
                                            }
                                            preview.camera = Some(output.camera);
                                            preview.tiles = output.tiles;
                                            let (run, stage) = output.countdown;
                                            if run == preview.run {
                                                preview.countdown_stage = stage;
                                            }
                                            preview.error = None;
                                        }
                                        Err(error) => {
                                            preview.error =
                                                Some(format!("谱面预览失败 · {error}").into());
                                        }
                                    }
                                }
                                if updated {
                                    editor.schedule_perf_idle_refresh(cx);
                                    cx.notify();
                                }
                            })
                            .is_ok()
                    });
                    if !matches!(update_ok, Ok(true)) {
                        break;
                    }
                }
            })
            .detach();
        Self {
            renderer,
            startup: None,
            image: None,
            camera: None,
            tiles: Arc::default(),
            countdown_stage: 0,
            error: None,
            perf: PerfStats::default(),
            last_view: None,
            generation: 0,
            run: 0,
            shader_revision: 0,
            inputs: Vec::new(),
        }
    }

    pub fn is_busy(&self) -> bool {
        self.renderer.is_stream_busy()
    }

    pub fn bump_shader_revision(&mut self) {
        self.shader_revision += 1;
        self.last_view = None;
    }

    pub fn restart(&mut self) {
        self.run += 1;
        self.countdown_stage = 0;
        self.inputs.clear();
    }

    pub fn input(&mut self, key: &str, time: f64, edge: &'static str) {
        let target = match key {
            "q" | "w" | "e" | "r" | "t" | "a" | "s" | "d" | "f" | "g" | "z" | "x" | "c" | "v"
            | "b" => "Action1",
            "y" | "u" | "i" | "o" | "p" | "h" | "j" | "k" | "l" | "m" | "n" => "Action2",
            "up" => "Up",
            "down" => "Down",
            "left" => "Left",
            "right" => "Right",
            "enter" => "Confirm",
            _ => "Any",
        };
        self.inputs.push((time, target, edge));
    }
}

impl Editor {
    pub(super) fn replace_preview_chart(
        &mut self,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        if let Some(image) = self.preview.image.take() {
            cx.drop_image(image, window);
        }
        self.preview.camera = None;
        self.preview.tiles = Arc::default();
        self.preview.error = None;
        self.preview.perf.reset();
        self.preview.last_view = None;
        self.preview.generation += 1;
        self.preview.renderer.set_playback(None);
        self.preview.renderer.cancel_stream(self.preview.generation);
        self.preview.restart();
    }

    pub(super) fn update_preview(&mut self, window: &mut Window, _cx: &mut Context<Self>) {
        if self.viewport_mode != ViewportMode::Chart
            || self.chart.is_none()
            || !matches!(self.preview.startup, Some(Ok(())))
            || matches!(self.job, Some(Job::Open | Job::Edit))
        {
            self.preview.renderer.set_playback(None);
            return;
        }
        let height = f32::from(self.areas[Surface::Board as usize].get().size.height);
        if height < 1.0 {
            self.preview.renderer.set_playback(None);
            return;
        }
        let half_height = ((height * window.scale_factor() * 0.5).round().max(1.0) as u32)
            .min(MAX_PREVIEW_HALF_HEIGHT);
        let use_mod_camera = self.playtest || self.preview_camera;
        let camera = (!use_mod_camera).then(|| {
            // Map the editor's center to the screen shader's authored-camera origin (0.5, 0.515).
            let tiles = height / self.camera.scale;
            let [x, y] = self.camera.center;
            ([x, -y - 0.015 * tiles], 0.0, 0.112 * tiles)
        });
        let view = FrameView {
            size: [3 * half_height, 2 * half_height],
            time: self.time,
            camera,
            run: self.preview.run,
            playtest: self.playtest,
            playtest_opening: self.playtest_opening,
            shader_revision: self.preview.shader_revision,
        };
        let duration = self.duration();
        let free_running = self.playing
            && self.speed > 0
            && !matches!(self.drag, Some(super::Drag::Scrub(_)))
            && !self.is_reloading()
            && self.time < duration;
        if free_running {
            self.preview.renderer.set_playback(Some(StreamPlayback {
                generation: self.preview.generation,
                base_view: view,
                anchor: Instant::now(),
                rate: f64::from(self.speed) / 100.0,
                duration,
            }));
            if !self.preview.inputs.is_empty() {
                self.preview.renderer.submit_stream(StreamFrameRequest {
                    generation: self.preview.generation,
                    view,
                    inputs: std::mem::take(&mut self.preview.inputs),
                });
            }
            self.preview.last_view = Some(view);
            return;
        }

        self.preview.renderer.set_playback(None);
        if self.preview.last_view == Some(view) && self.preview.inputs.is_empty() {
            return;
        }
        let request = StreamFrameRequest {
            generation: self.preview.generation,
            view,
            inputs: std::mem::take(&mut self.preview.inputs),
        };
        self.preview.last_view = Some(view);
        self.preview.renderer.submit_stream(request);
    }
}

pub(super) fn paint_countdown(
    stage: u8,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let text: SharedString = match stage {
        1 => "1",
        2 => "2",
        3 => "3",
        4 => "预备",
        5 => "开始！",
        _ => return,
    }
    .into();
    let color = rgb(if stage == 5 {
        theme::GREEN
    } else {
        theme::WHITE
    });
    let mut typeface = font(theme::FONT);
    typeface.weight = FontWeight::BOLD;
    let font_size = bounds.size.height
        * if stage == 5 {
            46.0 / 512.0
        } else {
            54.0 / 512.0
        };
    let line_height = bounds.size.height * 0.12;
    let run = TextRun {
        len: text.len(),
        font: typeface,
        color: color.into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window
        .text_system()
        .shape_line(text, font_size, &[run], None);
    let origin = point(
        bounds.origin.x + bounds.size.width * 0.495 - line.width / 2.0,
        bounds.origin.y + bounds.size.height * 0.277 - line_height / 2.0,
    );
    let _ = line.paint(origin, line_height, window, cx);
}

pub(super) fn fit_screen(bounds: Bounds<Pixels>) -> Bounds<Pixels> {
    let height = bounds.size.height.min(bounds.size.width / 1.5).max(px(0.0));
    let size = size(1.5 * height, height);
    Bounds::new(
        bounds.center() - point(size.width / 2.0, size.height / 2.0),
        size,
    )
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::{PERF_IDLE_TIMEOUT, PerfStats};

    #[test]
    fn computes_fps_and_frame_time_over_active_stream() {
        let mut perf = PerfStats::default();
        let start = Instant::now();
        for index in 0..=15 {
            let at = start + Duration::from_micros(index * 16_667);
            perf.record(at, Duration::from_micros(4_200));
        }
        let snapshot = perf.snapshot();
        let fps = snapshot.fps.expect("active stream should report fps");
        let frame_ms = snapshot.frame_ms.expect("active stream should report frame_ms");
        assert!((fps - 60.0).abs() < 1.0, "unexpected fps: {fps}");
        assert!((frame_ms - 16.67).abs() < 0.3, "unexpected frame_ms: {frame_ms}");
    }

    #[test]
    fn expires_to_idle_while_preserving_last_frame_time_and_resets_after_gap() {
        let mut perf = PerfStats::default();
        let start = Instant::now();
        perf.record(start, Duration::from_millis(5));
        perf.record(start + Duration::from_millis(20), Duration::from_millis(7));
        assert!(perf.snapshot().fps.is_some());

        let after_timeout = start + Duration::from_millis(20) + PERF_IDLE_TIMEOUT;
        assert!(!perf.expire_if_idle(after_timeout, true));
        assert!(perf.expire_if_idle(after_timeout, false));

        let idle = perf.snapshot();
        assert_eq!(idle.fps, None);
        assert!((idle.frame_ms.unwrap() - 7.0).abs() < 0.01);

        // 恢复渲染时不应被静默间隔拉低帧率
        let resumed = after_timeout + Duration::from_secs(2);
        perf.record(resumed, Duration::from_millis(3));
        perf.record(resumed + Duration::from_millis(25), Duration::from_millis(3));
        let fps = perf.snapshot().fps.expect("resumed stream should report fps");
        assert!((fps - 40.0).abs() < 0.5, "unexpected resumed fps: {fps}");
    }
}
