mod context;
mod gpu;
mod host;
mod post_process;
pub mod shader;

pub use shader::extract_error_line;

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex},
    thread,
    time::{Duration, Instant},
};

use async_channel::{Receiver, Sender, TryRecvError};
use gpui::RenderImage;
use image::RgbaImage;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::chart::ChartGeometry;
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

struct Atlas {
    geometry: ChartGeometry,
    size: [u32; 2],
    limits: [i32; 4],
    effects: f32,
    menu: f32,
    tile_addresses: Vec<u32>,
}

fn format_py_chart(source: &Value) -> Result<String, String> {
    let mut data = crate::convert::convert_imported_chart(source, None)?.data;
    if let Some(root) = data.as_object_mut() {
        let note_count = root
            .get("angle_data")
            .and_then(Value::as_array)
            .map(|angles| {
                angles
                    .iter()
                    .filter(|angle| angle.as_f64() != Some(999.0))
                    .count()
            });
        if let (Some(count), Some(settings)) = (
            note_count,
            root.get_mut("settings").and_then(Value::as_object_mut),
        ) && settings.contains_key("note_count")
        {
            settings.insert("note_count".to_owned(), serde_json::json!(count));
        }
    }
    crate::builder::py_literal::format_chart_py(&data)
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
    pub tiles: Arc<[TilePose]>,
    pub render_time: Duration,
    pub countdown: (u64, u8),
}

#[derive(Clone, Copy)]
pub struct TilePose {
    pub center: [f32; 2],
    pub scale: [f32; 2],
    pub angle: f32,
    pub opacity: f32,
    pub geometry: u32,
    pub half_width: f32,
}

impl TilePose {
    pub fn is_visible(self) -> bool {
        self.opacity > 0.0 && self.scale[0] != 0.0 && self.scale[1] != 0.0
    }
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
    pub playtest_opening: Option<(f64, usize)>,
    pub shader_revision: u64,
}

pub struct FrameRequest {
    pub view: FrameView,
    pub inputs: Vec<(f64, &'static str, &'static str)>,
}

pub struct StreamFrameRequest {
    pub generation: u64,
    pub view: FrameView,
    pub inputs: Vec<(f64, &'static str, &'static str)>,
}

pub struct StreamFrameEvent {
    pub generation: u64,
    pub result: Result<FrameOutput, String>,
}

#[derive(Clone, Copy)]
pub struct StreamPlayback {
    pub generation: u64,
    pub base_view: FrameView,
    pub anchor: Instant,
    pub rate: f64,
    pub duration: f64,
}

#[derive(Clone, Copy)]
pub struct StreamPerfSample {
    pub completed_at: Instant,
    pub render_time: Duration,
}

#[derive(Default)]
pub struct StreamBatch {
    pub latest: Option<StreamFrameEvent>,
    pub samples: Vec<(u64, StreamPerfSample)>,
}

const STREAM_FLUSH_DELAY: Duration = Duration::from_millis(2);
const MAX_STREAM_PERF_SAMPLES: usize = 2048;

#[derive(Default)]
struct StreamOutputState {
    latest: Option<StreamFrameEvent>,
    samples: Vec<(u64, StreamPerfSample)>,
}

struct StreamOutput {
    state: Mutex<StreamOutputState>,
    notify: Sender<()>,
}

impl StreamOutput {
    fn new(notify: Sender<()>) -> Self {
        Self {
            state: Mutex::new(StreamOutputState::default()),
            notify,
        }
    }

    fn push_frame(&self, generation: u64, output: FrameOutput, completed_at: Instant) {
        let render_time = output.render_time;
        let mut state = self.state.lock().unwrap();
        if state.samples.len() >= MAX_STREAM_PERF_SAMPLES {
            let drop_count = state.samples.len() - MAX_STREAM_PERF_SAMPLES + 1;
            state.samples.drain(..drop_count);
        }
        state.samples.push((
            generation,
            StreamPerfSample {
                completed_at,
                render_time,
            },
        ));
        state.latest = Some(StreamFrameEvent {
            generation,
            result: Ok(output),
        });
        drop(state);
        let _ = self.notify.try_send(());
    }

    fn push_error(&self, generation: u64, error: String) {
        let mut state = self.state.lock().unwrap();
        state.latest = Some(StreamFrameEvent {
            generation,
            result: Err(error),
        });
        drop(state);
        let _ = self.notify.try_send(());
    }

    fn take_batch(&self) -> StreamBatch {
        let mut state = self.state.lock().unwrap();
        StreamBatch {
            latest: state.latest.take(),
            samples: std::mem::take(&mut state.samples),
        }
    }
}

pub struct StreamReceiver {
    output: Arc<StreamOutput>,
    notify: Receiver<()>,
}

impl StreamReceiver {
    pub async fn recv_batch(&self) -> Option<StreamBatch> {
        self.notify.recv().await.ok()?;
        Some(self.output.take_batch())
    }
}

#[derive(Default)]
struct StreamState {
    pending: Option<StreamFrameRequest>,
    playback: Option<StreamPlayback>,
    min_generation: u64,
    control_pending: usize,
    in_flight: bool,
    closed: bool,
}

#[derive(Default)]
struct StreamMailbox {
    state: Mutex<StreamState>,
    wake: Condvar,
}

impl StreamMailbox {
    fn submit(&self, request: StreamFrameRequest) {
        let mut state = self.state.lock().unwrap();
        if request.generation < state.min_generation {
            return;
        }
        match &mut state.pending {
            Some(existing) if existing.generation == request.generation => {
                existing.view = request.view;
                existing.inputs.extend(request.inputs);
            }
            slot => {
                *slot = Some(request);
            }
        }
        self.wake.notify_one();
    }

    fn set_playback(&self, playback: Option<StreamPlayback>) {
        let mut state = self.state.lock().unwrap();
        if let Some(pb) = playback
            && pb.generation < state.min_generation
        {
            return;
        }
        state.playback = playback;
        if playback.is_some() {
            self.wake.notify_one();
        }
    }

    fn cancel(&self, min_generation: u64) {
        let mut state = self.state.lock().unwrap();
        state.min_generation = state.min_generation.max(min_generation);
        if state
            .pending
            .as_ref()
            .is_some_and(|request| request.generation < state.min_generation)
        {
            state.pending = None;
        }
        if state
            .playback
            .is_some_and(|playback| playback.generation < state.min_generation)
        {
            state.playback = None;
        }
        self.wake.notify_one();
    }

    #[cfg(test)]
    fn take_pending(&self) -> Option<StreamFrameRequest> {
        let mut state = self.state.lock().unwrap();
        let min_generation = state.min_generation;
        if let Some(request) = state.pending.take()
            && request.generation >= min_generation
        {
            state.in_flight = true;
            return Some(request);
        }
        None
    }

    fn min_generation(&self) -> u64 {
        self.state.lock().unwrap().min_generation
    }

    fn set_in_flight(&self, in_flight: bool) {
        self.state.lock().unwrap().in_flight = in_flight;
    }

    fn is_busy(&self) -> bool {
        let state = self.state.lock().unwrap();
        state.pending.is_some() || state.playback.is_some() || state.in_flight
    }
}

enum Command {
    ReadPy(PathBuf, Sender<Result<Value, String>>),
    FormatPy(Value, Sender<Result<String, String>>),
    Compile(Value, String, Sender<Result<ChartGeometry, String>>),
    AtlasStats(Sender<Option<AtlasStats>>),
    SetBackgroundShader(Option<String>, Sender<Result<Option<String>, String>>),
    Frame(FrameRequest, Sender<Result<FrameOutput, String>>),
    InspectFrame(FrameRequest, Sender<Result<FrameInspection, String>>),
    RenderRgba(FrameRequest, Sender<Result<RgbaFrameOutput, String>>),
}

struct PreviewInner {
    commands: Sender<Command>,
    mailbox: Arc<StreamMailbox>,
}

impl Drop for PreviewInner {
    fn drop(&mut self) {
        let mut state = self.mailbox.state.lock().unwrap();
        state.closed = true;
        self.mailbox.wake.notify_all();
    }
}

#[derive(Clone)]
pub struct Preview(Arc<PreviewInner>);

impl Preview {
    pub fn start() -> (Self, Receiver<Result<(), String>>, StreamReceiver) {
        let (commands, inbox) = async_channel::unbounded();
        let (ready, status) = async_channel::bounded(1);
        let (notify_tx, notify_rx) = async_channel::bounded(1);
        let stream_output = Arc::new(StreamOutput::new(notify_tx));
        let worker_output = Arc::clone(&stream_output);
        let mailbox = Arc::new(StreamMailbox::default());
        let worker_mailbox = Arc::clone(&mailbox);
        thread::spawn(move || {
            let locations = crate::resources::resolve_runtime().map(|runtime| {
                (runtime.root, runtime.python, runtime.exe_dir.join("cache"))
            });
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
            let mut last_playback_pos: Option<(u64, u64, f64)> = None;

            loop {
                let mut channel_closed = false;
                loop {
                    match inbox.try_recv() {
                        Ok(command) => {
                            {
                                let mut state = worker_mailbox.state.lock().unwrap();
                                state.control_pending = state.control_pending.saturating_sub(1);
                            }
                            if matches!(command, Command::Compile(..)) {
                                last_playback_pos = None;
                            }
                            Self::handle_command(
                                command,
                                &mut host,
                                &mut gpu,
                                &mut upload_error,
                                &mut last_atlas_stats,
                            );
                        }
                        Err(TryRecvError::Empty) => break,
                        Err(TryRecvError::Closed) => {
                            channel_closed = true;
                            break;
                        }
                    }
                }
                if channel_closed {
                    break;
                }

                let next_stream = {
                    let mut state = worker_mailbox.state.lock().unwrap();
                    if state.closed {
                        break;
                    }
                    if state.control_pending > 0 {
                        continue;
                    }
                    let min_generation = state.min_generation;
                    let candidate = match state.pending.take() {
                        Some(request) if request.generation >= min_generation => Some(request),
                        _ => state
                            .playback
                            .filter(|pb| pb.generation >= min_generation)
                            .map(|pb| {
                                let mut time = (pb.base_view.time
                                    + pb.anchor.elapsed().as_secs_f64() * pb.rate)
                                    .min(pb.duration);
                                // 防止主线程 VSync 锚点轻微抖动导致时间倒退并触发 preview.py 重建状态
                                if let Some((prev_gen, prev_run, prev_time)) = last_playback_pos
                                    && prev_gen == pb.generation
                                    && prev_run == pb.base_view.run
                                    && time < prev_time
                                    && prev_time - time < 0.05
                                {
                                    time = prev_time;
                                }
                                StreamFrameRequest {
                                    generation: pb.generation,
                                    view: FrameView {
                                        time,
                                        ..pb.base_view
                                    },
                                    inputs: Vec::new(),
                                }
                            }),
                    };
                    if candidate.is_some() {
                        state.in_flight = true;
                    }
                    candidate
                };

                if let Some(request) = next_stream {
                    let started = Instant::now();
                    let generation = request.generation;
                    let view = request.view;
                    last_playback_pos = Some((generation, view.run, view.time));
                    let outcome = (|| {
                        if let Some(error) = &upload_error {
                            return Err(error.clone());
                        }
                        let output = gpu.as_mut().map_err(|error| error.clone())?;
                        let size = output.frame_size(view.size);
                        let payload = host
                            .as_mut()
                            .map_err(|error| error.clone())?
                            .frame(
                                FrameRequest {
                                    view,
                                    inputs: request.inputs,
                                },
                                size,
                            )?;
                        output.submit_stream_frame(
                            generation,
                            size,
                            view.time,
                            payload.song_time,
                            payload.uniforms,
                            &payload.effects,
                            payload.camera,
                            !view.playtest,
                            (view.run, payload.countdown_stage),
                            started,
                        )
                    })();
                    match outcome {
                        Ok(Some((frame_gen, output))) => {
                            if frame_gen >= worker_mailbox.min_generation() {
                                worker_output.push_frame(frame_gen, output, Instant::now());
                            }
                        }
                        Ok(None) => {}
                        Err(error) => {
                            if let Ok(output) = &mut gpu {
                                output.discard_stream_pending();
                            }
                            if generation >= worker_mailbox.min_generation() {
                                worker_output.push_error(generation, error);
                            }
                        }
                    }
                    continue;
                }

                let has_pending_pbo = gpu.as_ref().is_ok_and(Gpu::has_stream_pending);
                if has_pending_pbo {
                    let should_flush = {
                        let mut state = worker_mailbox.state.lock().unwrap();
                        let mut remaining = STREAM_FLUSH_DELAY;
                        while state.pending.is_none()
                            && state.playback.is_none()
                            && state.control_pending == 0
                            && !state.closed
                        {
                            let (next_state, wait_result) =
                                worker_mailbox.wake.wait_timeout(state, remaining).unwrap();
                            state = next_state;
                            if wait_result.timed_out() {
                                break;
                            }
                            remaining = Duration::ZERO;
                        }
                        state.pending.is_none()
                            && state.playback.is_none()
                            && state.control_pending == 0
                            && !state.closed
                    };
                    if should_flush {
                        let flushed = match &mut gpu {
                            Ok(output) => output.flush_stream_pending(),
                            Err(error) => Err(error.clone()),
                        };
                        match flushed {
                            Ok(Some((frame_gen, output))) => {
                                if frame_gen >= worker_mailbox.min_generation() {
                                    worker_output.push_frame(frame_gen, output, Instant::now());
                                }
                            }
                            Ok(None) => {}
                            Err(error) => {
                                if let Ok(output) = &mut gpu {
                                    output.discard_stream_pending();
                                }
                                worker_output
                                    .push_error(worker_mailbox.min_generation(), error);
                            }
                        }
                        worker_mailbox.set_in_flight(false);
                    }
                    continue;
                }

                let mut state = worker_mailbox.state.lock().unwrap();
                state.in_flight = false;
                while state.pending.is_none()
                    && state.playback.is_none()
                    && state.control_pending == 0
                    && !state.closed
                {
                    state = worker_mailbox.wake.wait(state).unwrap();
                }
                if state.closed {
                    break;
                }
            }
        });
        (
            Self(Arc::new(PreviewInner { commands, mailbox })),
            status,
            StreamReceiver {
                output: stream_output,
                notify: notify_rx,
            },
        )
    }

    fn handle_command(
        command: Command,
        host: &mut Result<ChartHost, String>,
        gpu: &mut Result<Gpu, String>,
        upload_error: &mut Option<String>,
        last_atlas_stats: &mut Option<AtlasStats>,
    ) {
        match command {
            Command::ReadPy(path, reply) => {
                let result = host
                    .as_mut()
                    .map_err(|error| error.clone())
                    .and_then(|host| host.read_py(&path));
                let _ = reply.send_blocking(result);
            }
            Command::FormatPy(source, reply) => {
                let result = format_py_chart(&source);
                let _ = reply.send_blocking(result);
            }
            Command::Compile(source, stem, reply) => {
                let result = host
                    .as_mut()
                    .map_err(|error| error.clone())
                    .and_then(|host| host.compile(source, stem))
                    .map(|(atlas, rgb)| {
                        *last_atlas_stats = Some(atlas.stats());
                        if let Ok(gpu) = gpu.as_mut() {
                            *upload_error = gpu.upload(&atlas, &rgb).err();
                        }
                        atlas.geometry
                    });
                let _ = reply.send_blocking(result);
            }
            Command::AtlasStats(reply) => {
                let _ = reply.send_blocking(*last_atlas_stats);
            }
            Command::SetBackgroundShader(source, reply) => {
                let result = gpu
                    .as_mut()
                    .map_err(|error| error.clone())
                    .and_then(|gpu| gpu.set_background_shader(source.as_deref()));
                let _ = reply.send_blocking(result);
            }
            Command::Frame(request, reply) => {
                let started = Instant::now();
                let result = (|| {
                    if let Some(error) = upload_error.as_ref() {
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
                        tiles: Arc::default(),
                        countdown: (view.run, payload.countdown_stage),
                        render_time: started.elapsed(),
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
                    if let Some(error) = upload_error.as_ref() {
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

    async fn send_command<T>(&self, build: impl FnOnce(Sender<T>) -> Command) -> Result<T, String> {
        let (reply, response) = async_channel::bounded(1);
        {
            let mut state = self.0.mailbox.state.lock().unwrap();
            state.control_pending += 1;
        }
        if self.0.commands.send(build(reply)).await.is_err() {
            let mut state = self.0.mailbox.state.lock().unwrap();
            state.control_pending = state.control_pending.saturating_sub(1);
            return Err("模组预览已退出".to_owned());
        }
        self.0.mailbox.wake.notify_one();
        response.recv().await.map_err(|_| "模组预览已退出".to_owned())
    }

    pub fn submit_stream(&self, request: StreamFrameRequest) {
        self.0.mailbox.submit(request);
    }

    pub fn set_playback(&self, playback: Option<StreamPlayback>) {
        self.0.mailbox.set_playback(playback);
    }

    pub fn cancel_stream(&self, min_generation: u64) {
        self.0.mailbox.cancel(min_generation);
    }

    pub fn is_stream_busy(&self) -> bool {
        self.0.mailbox.is_busy()
    }

    pub async fn read_py(&self, path: &Path) -> Result<Value, String> {
        let path = path.to_path_buf();
        self.send_command(|reply| Command::ReadPy(path, reply))
            .await?
    }

    pub async fn format_py(&self, source: &Value) -> Result<String, String> {
        let source = source.clone();
        self.send_command(|reply| Command::FormatPy(source, reply))
            .await?
    }

    pub async fn atlas_stats(&self) -> Result<Option<AtlasStats>, String> {
        self.send_command(Command::AtlasStats).await
    }

    pub async fn compile(
        &self,
        source: &Value,
        path: Option<&Path>,
    ) -> Result<ChartGeometry, String> {
        let stem = path
            .and_then(Path::file_stem)
            .and_then(|stem| stem.to_str())
            .unwrap_or_default()
            .to_owned();
        let source = source.clone();
        self.send_command(|reply| Command::Compile(source, stem, reply))
            .await?
    }

    pub async fn set_background_shader(
        &self,
        source: Option<String>,
    ) -> Result<Option<String>, String> {
        self.send_command(|reply| Command::SetBackgroundShader(source, reply))
            .await?
    }

    #[allow(dead_code)]
    pub async fn frame(&self, frame: FrameRequest) -> Result<FrameOutput, String> {
        self.send_command(|reply| Command::Frame(frame, reply))
            .await?
    }

    pub async fn inspect_frame(&self, frame: FrameRequest) -> Result<FrameInspection, String> {
        self.send_command(|reply| Command::InspectFrame(frame, reply))
            .await?
    }

    pub async fn render_rgba(&self, frame: FrameRequest) -> Result<RgbaFrameOutput, String> {
        self.send_command(|reply| Command::RenderRgba(frame, reply))
            .await?
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::Arc,
        time::{Duration, Instant},
    };

    use gpui::RenderImage;
    use image::{Frame, RgbaImage};

    use super::{
        FrameOutput, FrameView, StreamFrameRequest, StreamMailbox, StreamOutput, StreamPlayback,
        ViewCamera,
    };

    fn dummy_view(time: f64) -> FrameView {
        FrameView {
            size: [1500, 1000],
            time,
            camera: None,
            run: 1,
            playtest: false,
            playtest_opening: None,
            shader_revision: 0,
        }
    }

    fn dummy_frame_output(tag: u8, render_ms: u64) -> FrameOutput {
        let image = RgbaImage::from_raw(1, 1, vec![tag, tag, tag, 255]).unwrap();
        FrameOutput {
            tiles: Arc::default(),
            image: Arc::new(RenderImage::new([Frame::new(image)])),
            camera: ViewCamera {
                focus: [0.0, 0.0],
                rotation: 0.0,
                zoom: 1.0,
                origin: [0.5, 0.5],
                grid_scale: [0.1, -0.1],
            },
            render_time: Duration::from_millis(render_ms),
            countdown: (1, 0),
        }
    }

    #[test]
    fn mailbox_coalesces_view_without_dropping_inputs_and_respects_cancel() {
        let mailbox = StreamMailbox::default();
        mailbox.submit(StreamFrameRequest {
            generation: 1,
            view: dummy_view(1.0),
            inputs: vec![(1.0, "Action1", "Down")],
        });
        mailbox.submit(StreamFrameRequest {
            generation: 1,
            view: dummy_view(1.5),
            inputs: vec![(1.4, "Action2", "Down")],
        });
        assert!(mailbox.is_busy());

        let pending = mailbox.take_pending().expect("pending request");
        assert_eq!(pending.view.time, 1.5);
        assert_eq!(
            pending.inputs,
            vec![(1.0, "Action1", "Down"), (1.4, "Action2", "Down")]
        );

        mailbox.submit(StreamFrameRequest {
            generation: 1,
            view: dummy_view(2.0),
            inputs: Vec::new(),
        });
        mailbox.cancel(2);
        assert!(mailbox.take_pending().is_none());

        mailbox.submit(StreamFrameRequest {
            generation: 1,
            view: dummy_view(2.5),
            inputs: Vec::new(),
        });
        assert!(mailbox.take_pending().is_none());

        mailbox.submit(StreamFrameRequest {
            generation: 2,
            view: dummy_view(0.5),
            inputs: Vec::new(),
        });
        let latest = mailbox.take_pending().expect("new generation request");
        assert_eq!(latest.generation, 2);
        assert_eq!(latest.view.time, 0.5);
    }

    #[test]
    fn stream_output_retains_latest_image_and_all_perf_samples() {
        let (tx, rx) = async_channel::bounded(1);
        let output = StreamOutput::new(tx);
        let t0 = Instant::now();
        for i in 1..=5u8 {
            output.push_frame(
                1,
                dummy_frame_output(i, u64::from(i)),
                t0 + Duration::from_millis(u64::from(i)),
            );
        }
        assert!(rx.try_recv().is_ok());
        assert!(rx.try_recv().is_err());

        let batch = output.take_batch();
        assert_eq!(batch.samples.len(), 5);
        assert_eq!(
            batch
                .samples
                .iter()
                .map(|(generation, s)| (*generation, s.render_time.as_millis()))
                .collect::<Vec<_>>(),
            vec![(1, 1), (1, 2), (1, 3), (1, 4), (1, 5)]
        );
        let latest = batch.latest.expect("latest image").result.unwrap();
        assert_eq!(latest.image.as_bytes(0).unwrap(), &[5, 5, 5, 255]);
    }

    #[test]
    fn mailbox_playback_respects_generation_and_cancel() {
        let mailbox = StreamMailbox::default();
        let pb1 = StreamPlayback {
            generation: 1,
            base_view: dummy_view(3.0),
            anchor: Instant::now(),
            rate: 1.0,
            duration: 60.0,
        };
        mailbox.set_playback(Some(pb1));
        assert!(mailbox.is_busy());

        mailbox.cancel(2);
        assert!(!mailbox.is_busy());

        // 过期代写入应被直接忽略
        mailbox.set_playback(Some(pb1));
        assert!(!mailbox.is_busy());

        let pb2 = StreamPlayback {
            generation: 2,
            ..pb1
        };
        mailbox.set_playback(Some(pb2));
        assert!(mailbox.is_busy());

        mailbox.set_playback(None);
        assert!(!mailbox.is_busy());
    }
}
