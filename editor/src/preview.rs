mod context;
mod gpu;
mod host;
mod post_process;
pub mod shader;

pub use shader::extract_error_line;

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    thread,
};

use async_channel::{Receiver, Sender};
use gpui::RenderImage;
use image::RgbaImage;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::chart::Step;
use gpu::Gpu;
pub use host::FrameState;
use host::ChartHost;
pub use post_process::FrameEffects;

#[derive(Clone, Copy, Debug, Serialize)]
pub struct AtlasStats {
    pub size: [u32; 2],
    pub bucket_probes: i32,
    pub cell_tiles: i32,
    pub channel_tweens: i32,
    pub effect_tweens: i32,
}

#[derive(Deserialize)]
struct Atlas {
    steps: Vec<Step>,
    size: [u32; 2],
    limits: [i32; 4],
    effects: f32,
    menu: f32,
}

impl Atlas {
    fn stats(&self) -> AtlasStats {
        AtlasStats {
            size: self.size,
            bucket_probes: self.limits[0],
            cell_tiles: self.limits[1],
            channel_tweens: self.limits[2],
            effect_tweens: self.limits[3],
        }
    }
}

#[derive(Clone, Copy, Deserialize, Serialize)]
pub struct ViewCamera {
    pub focus: [f32; 2],
    pub rotation: f32,
    pub zoom: f32,
    pub origin: [f32; 2],
    pub grid_scale: [f32; 2],
}

pub struct FrameOutput {
    pub image: Arc<RenderImage>,
    pub camera: ViewCamera,
}

#[derive(Serialize)]
pub struct FrameInspection {
    pub song_time: f32,
    pub camera: ViewCamera,
    pub state: FrameState,
    pub effects: FrameEffects,
}

pub struct RgbaFrameOutput {
    pub image: RgbaImage,
    pub camera: ViewCamera,
    pub song_time: f32,
}

#[derive(Clone, Copy, PartialEq)]
pub struct FrameView {
    pub size: [u32; 2],
    pub time: f64,
    pub camera: Option<([f32; 2], f32, f32)>,
    pub run: u64,
    pub playtest: bool,
    pub shader_revision: u64,
}

pub struct FrameRequest {
    pub view: FrameView,
    pub inputs: Vec<(f64, &'static str, &'static str)>,
}

enum Command {
    ReadPy(PathBuf, Sender<Result<Value, String>>),
    FormatPy(Value, Sender<Result<String, String>>),
    Compile(Value, String, Sender<Result<Vec<Step>, String>>),
    AtlasStats(Sender<Option<AtlasStats>>),
    SetBackgroundShader(Option<String>, Sender<Result<Option<String>, String>>),
    Frame(FrameRequest, Sender<Result<FrameOutput, String>>),
    InspectFrame(FrameRequest, Sender<Result<FrameInspection, String>>),
    RenderRgba(FrameRequest, Sender<Result<RgbaFrameOutput, String>>),
}

#[derive(Clone)]
pub struct Preview(Sender<Command>);

impl Preview {
    pub fn start() -> (Self, Receiver<Result<(), String>>) {
        let (commands, inbox) = async_channel::unbounded();
        let (ready, status) = async_channel::bounded(1);
        thread::spawn(move || {
            let locations = (|| {
                let executable = std::env::current_exe().map_err(|error| error.to_string())?;
                let directory = executable.parent().ok_or("无法确定编辑器路径")?;
                let bundled = directory.join("resources");
                let (root, python) = if bundled.join("editor/preview.py").is_file() {
                    let python = if cfg!(target_os = "windows") {
                        bundled.join("python/python.exe")
                    } else {
                        bundled.join("python/bin/python")
                    };
                    (bundled, python)
                } else {
                    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
                    let python = if cfg!(target_os = "windows") {
                        repo.join(".venv/Scripts/python.exe")
                    } else {
                        repo.join(".venv/bin/python")
                    };
                    (repo, python)
                };
                Ok::<_, String>((root, python, directory.join("cache")))
            })();
            let (root, python, cache) = match locations {
                Ok(locations) => locations,
                Err(error) => {
                    let _ = ready.send_blocking(Err(error));
                    return;
                }
            };
            let mut host = ChartHost::new(&root, &python);
            let mut gpu = Gpu::new(&root, &cache);
            let ready_result = gpu.as_ref().map(|_| ()).map_err(Clone::clone);
            let _ = ready.send_blocking(ready_result);
            let mut upload_error = None;
            let mut last_atlas_stats: Option<AtlasStats> = None;

            while let Ok(command) = inbox.recv_blocking() {
                match command {
                    Command::ReadPy(path, reply) => {
                        let result = host
                            .as_mut()
                            .map_err(|error| error.clone())
                            .and_then(|host| host.read_py(&path));
                        let _ = reply.send_blocking(result);
                    }
                    Command::FormatPy(source, reply) => {
                        let result = host
                            .as_mut()
                            .map_err(|error| error.clone())
                            .and_then(|host| host.format_py(source));
                        let _ = reply.send_blocking(result);
                    }
                    Command::Compile(source, stem, reply) => {
                        let result = host
                            .as_mut()
                            .map_err(|error| error.clone())
                            .and_then(|host| host.compile(source, stem))
                            .map(|(atlas, rgb)| {
                                last_atlas_stats = Some(atlas.stats());
                                if let Ok(gpu) = &mut gpu {
                                    upload_error = gpu.upload(&atlas, &rgb).err();
                                }
                                atlas.steps
                            });
                        let _ = reply.send_blocking(result);
                    }
                    Command::AtlasStats(reply) => {
                        let _ = reply.send_blocking(last_atlas_stats);
                    }
                    Command::SetBackgroundShader(source, reply) => {
                        let result = gpu
                            .as_mut()
                            .map_err(|error| error.clone())
                            .and_then(|gpu| gpu.set_background_shader(source.as_deref()));
                        let _ = reply.send_blocking(result);
                    }
                    Command::Frame(request, reply) => {
                        let result = (|| {
                            if let Some(error) = &upload_error {
                                return Err(error.clone());
                            }
                            let output = gpu.as_mut().map_err(|error| error.clone())?;
                            let view = request.view;
                            let size = output.frame_size(view.size);
                            let payload = host
                                .as_mut()
                                .map_err(|error| error.clone())?
                                .frame(request, size)?;
                            let image = output.render(
                                size,
                                view.time,
                                payload.song_time,
                                payload.uniforms,
                                &payload.effects,
                            )?;
                            Ok(FrameOutput {
                                image,
                                camera: payload.camera,
                            })
                        })();
                        let _ = reply.send_blocking(result);
                    }
                    Command::InspectFrame(request, reply) => {
                        let result = (|| {
                            let view = request.view;
                            let size = [view.size[0].max(1), view.size[1].max(1)];
                            let payload = host
                                .as_mut()
                                .map_err(|error| error.clone())?
                                .frame(request, size)?;
                            Ok(FrameInspection {
                                song_time: payload.song_time,
                                camera: payload.camera,
                                state: payload.state,
                                effects: payload.effects,
                            })
                        })();
                        let _ = reply.send_blocking(result);
                    }
                    Command::RenderRgba(request, reply) => {
                        let result = (|| {
                            if let Some(error) = &upload_error {
                                return Err(error.clone());
                            }
                            let output = gpu.as_mut().map_err(|error| error.clone())?;
                            let view = request.view;
                            let size = output.frame_size(view.size);
                            let payload = host
                                .as_mut()
                                .map_err(|error| error.clone())?
                                .frame(request, size)?;
                            let image = output.render_rgba(
                                size,
                                view.time,
                                payload.song_time,
                                payload.uniforms,
                                &payload.effects,
                            )?;
                            Ok(RgbaFrameOutput {
                                image,
                                camera: payload.camera,
                                song_time: payload.song_time,
                            })
                        })();
                        let _ = reply.send_blocking(result);
                    }
                }
            }
        });
        (Self(commands), status)
    }

    pub async fn read_py(&self, path: &Path) -> Result<Value, String> {
        let (reply, response) = async_channel::bounded(1);
        self.0
            .send(Command::ReadPy(path.to_path_buf(), reply))
            .await
            .map_err(|_| "模组预览已退出")?;
        response.recv().await.map_err(|_| "模组预览已退出".to_owned())?
    }

    pub async fn format_py(&self, source: &Value) -> Result<String, String> {
        let (reply, response) = async_channel::bounded(1);
        self.0
            .send(Command::FormatPy(source.clone(), reply))
            .await
            .map_err(|_| "模组预览已退出")?;
        response.recv().await.map_err(|_| "模组预览已退出".to_owned())?
    }

    pub async fn atlas_stats(&self) -> Result<Option<AtlasStats>, String> {
        let (reply, response) = async_channel::bounded(1);
        self.0
            .send(Command::AtlasStats(reply))
            .await
            .map_err(|_| "模组预览已退出")?;
        response.recv().await.map_err(|_| "模组预览已退出".to_owned())
    }

    pub async fn compile(&self, source: &Value, path: Option<&Path>) -> Result<Vec<Step>, String> {
        let stem = path
            .and_then(Path::file_stem)
            .and_then(|stem| stem.to_str())
            .unwrap_or_default();
        let (reply, response) = async_channel::bounded(1);
        self.0
            .send(Command::Compile(source.clone(), stem.to_owned(), reply))
            .await
            .map_err(|_| "模组预览已退出")?;
        response.recv().await.map_err(|_| "模组预览已退出".to_owned())?
    }

    pub async fn set_background_shader(
        &self,
        source: Option<String>,
    ) -> Result<Option<String>, String> {
        let (reply, response) = async_channel::bounded(1);
        self.0
            .send(Command::SetBackgroundShader(source, reply))
            .await
            .map_err(|_| "模组预览已退出")?;
        response.recv().await.map_err(|_| "模组预览已退出".to_owned())?
    }

    pub async fn frame(&self, frame: FrameRequest) -> Result<FrameOutput, String> {
        let (reply, response) = async_channel::bounded(1);
        self.0
            .send(Command::Frame(frame, reply))
            .await
            .map_err(|_| "模组预览已退出")?;
        response.recv().await.map_err(|_| "模组预览已退出".to_owned())?
    }

    pub async fn inspect_frame(&self, frame: FrameRequest) -> Result<FrameInspection, String> {
        let (reply, response) = async_channel::bounded(1);
        self.0
            .send(Command::InspectFrame(frame, reply))
            .await
            .map_err(|_| "模组预览已退出")?;
        response.recv().await.map_err(|_| "模组预览已退出".to_owned())?
    }

    pub async fn render_rgba(&self, frame: FrameRequest) -> Result<RgbaFrameOutput, String> {
        let (reply, response) = async_channel::bounded(1);
        self.0
            .send(Command::RenderRgba(frame, reply))
            .await
            .map_err(|_| "模组预览已退出")?;
        response.recv().await.map_err(|_| "模组预览已退出".to_owned())?
    }
}
