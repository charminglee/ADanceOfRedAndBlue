use std::sync::Arc;

use gpui::{Bounds, Context, Pixels, RenderImage, SharedString, Window, point, px, size};

use super::{Editor, Job, Surface};
use crate::preview::{FrameRequest, FrameView, Preview, ViewCamera};

pub(super) struct BoardPreview {
    pub renderer: Preview,
    pub startup: Option<Result<(), SharedString>>,
    pub image: Option<Arc<RenderImage>>,
    pub camera: Option<ViewCamera>,
    pub error: Option<SharedString>,
    pending: bool,
    last_view: Option<FrameView>,
    generation: u64,
    run: u64,
    shader_revision: u64,
    inputs: Vec<(f64, &'static str, &'static str)>,
}

impl BoardPreview {
    pub fn new(cx: &mut Context<Editor>) -> Self {
        let (renderer, startup) = Preview::start();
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
        Self {
            renderer,
            startup: None,
            image: None,
            camera: None,
            error: None,
            pending: false,
            last_view: None,
            generation: 0,
            run: 0,
            shader_revision: 0,
            inputs: Vec::new(),
        }
    }

    pub fn bump_shader_revision(&mut self) {
        self.shader_revision += 1;
        self.last_view = None;
    }

    pub fn restart(&mut self) {
        self.run += 1;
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
        self.preview.error = None;
        self.preview.last_view = None;
        self.preview.generation += 1;
        self.preview.restart();
    }

    pub(super) fn update_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.chart.is_none()
            || !matches!(self.preview.startup, Some(Ok(())))
            || self.preview.pending
            || matches!(self.job, Some(Job::Open | Job::Edit))
        {
            return;
        }
        let height = f32::from(self.areas[Surface::Board as usize].get().size.height);
        if height < 1.0 {
            return;
        }
        let half_height = (height * window.scale_factor() * 0.5).round().max(1.0) as u32;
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
            shader_revision: self.preview.shader_revision,
        };
        if self.preview.last_view == Some(view) && self.preview.inputs.is_empty() {
            return;
        }
        let request = FrameRequest {
            view,
            inputs: std::mem::take(&mut self.preview.inputs),
        };
        self.preview.last_view = Some(view);
        self.preview.pending = true;
        let generation = self.preview.generation;
        let renderer = self.preview.renderer.clone();
        let editor = cx.weak_entity();
        window
            .spawn(cx, async move |cx| {
                let result = renderer.frame(request).await;
                let _ = cx.update(|window, app| {
                    let _ = editor.update(app, |editor, cx| {
                        let preview = &mut editor.preview;
                        preview.pending = false;
                        if preview.generation == generation {
                            match result {
                                Ok(output) => {
                                    if let Some(old) = preview.image.replace(output.image) {
                                        let _ = window.drop_image(old);
                                    }
                                    preview.camera = Some(output.camera);
                                    preview.error = None;
                                }
                                Err(error) => {
                                    preview.error = Some(format!("谱面预览失败 · {error}").into())
                                }
                            }
                        }
                        cx.notify();
                    });
                });
            })
            .detach();
    }
}

pub(super) fn fit_screen(bounds: Bounds<Pixels>) -> Bounds<Pixels> {
    let height = bounds.size.height.min(bounds.size.width / 1.5).max(px(0.0));
    let size = size(1.5 * height, height);
    Bounds::new(
        bounds.center() - point(size.width / 2.0, size.height / 2.0),
        size,
    )
}
