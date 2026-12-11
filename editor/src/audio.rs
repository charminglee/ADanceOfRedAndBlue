use std::{
    fs::File,
    io::Cursor,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};

use rodio::{
    Decoder, DeviceTrait, OutputStream, OutputStreamBuilder, Sink, Source,
    buffer::SamplesBuffer,
    cpal::{self, traits::HostTrait},
};

use serde::{Deserialize, Serialize};

pub const PEAKS_PER_SECOND: usize = 100;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BeatSound {
    #[default]
    Default,
    Off,
    HiHat,
    Kick,
    Shaker,
    Cymbal,
}

impl BeatSound {
    pub const OPTIONS: [Self; 6] = [
        Self::Default,
        Self::Off,
        Self::HiHat,
        Self::Kick,
        Self::Shaker,
        Self::Cymbal,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "默认",
            Self::Off => "关闭",
            Self::HiHat => "高帽镲",
            Self::Kick => "底鼓",
            Self::Shaker => "沙槌",
            Self::Cymbal => "镲片",
        }
    }

    pub(crate) fn percussion_sample(self) -> Option<SamplesBuffer> {
        match self {
            Self::Default | Self::Off => None,
            Self::Kick => Some(kick_sample()),
            Self::HiHat | Self::Shaker | Self::Cymbal => Some(percussion(self)),
        }
    }
}

pub struct Track {
    pub path: PathBuf,
    pub name: String,
    pub duration: f64,
    peaks: Vec<f32>,
}

impl Track {
    pub fn read(path: PathBuf) -> Result<Self, String> {
        let name = path
            .file_stem()
            .unwrap_or(path.as_os_str())
            .to_string_lossy()
            .into_owned();
        let file = File::open(&path).map_err(|error| format!("{name}：{error}"))?;
        let decoder = Decoder::try_from(file).map_err(|error| format!("{name}：{error}"))?;
        let samples_per_second = decoder.sample_rate() as usize * decoder.channels() as usize;
        if samples_per_second == 0 {
            return Err(format!("{name} 的采样率或声道数无效"));
        }
        let mut peaks = Vec::<f32>::new();
        let mut count = 0;
        for (index, sample) in decoder.enumerate() {
            let bucket = index * PEAKS_PER_SECOND / samples_per_second;
            if bucket >= peaks.len() {
                peaks.resize(bucket + 1, 0.0);
            }
            peaks[bucket] = peaks[bucket].max(sample.abs());
            count = index + 1;
        }
        if count == 0 {
            return Err(format!("{name} 没有可用的音频采样"));
        }
        let duration = count as f64 / samples_per_second as f64;
        Ok(Self {
            path,
            name,
            duration,
            peaks,
        })
    }

    pub fn from_peaks(path: PathBuf, name: String, duration: f64, peaks: Vec<f32>) -> Self {
        Self {
            path,
            name,
            duration,
            peaks,
        }
    }

    pub fn peaks(&self) -> &[f32] {
        &self.peaks
    }

    pub fn peak(&self, time: f64, span: f64) -> Option<f32> {
        let first = (time * PEAKS_PER_SECOND as f64) as usize;
        let end = (((time + span) * PEAKS_PER_SECOND as f64).ceil() as usize).min(self.peaks.len());
        self.peaks
            .get(first..end)
            .filter(|slice| !slice.is_empty())
            .map(|slice| slice.iter().copied().fold(0.0, f32::max).min(1.0))
    }
}

enum Command {
    Play {
        tracks: Vec<Option<(PathBuf, bool)>>,
        time: f64,
        rate: f32,
    },
    SetMuted(Vec<bool>),
    Stop,
    Tick(BeatSound, bool),
}

const HEALTH_CHECK_INTERVAL: Duration = Duration::from_millis(350);
const IDLE_RELEASE_TIMEOUT: Duration = Duration::from_secs(5);

struct ActiveOutput {
    stream: OutputStream,
    device_name: Option<String>,
    broken: Arc<AtomicBool>,
}

impl ActiveOutput {
    fn open() -> Option<Self> {
        let device = cpal::default_host().default_output_device()?;
        let device_name = device.name().ok();
        let broken = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&broken);
        let mut stream = OutputStreamBuilder::from_device(device)
            .ok()?
            .with_error_callback(move |_| flag.store(true, Ordering::Release))
            .open_stream_or_fallback()
            .ok()?;
        stream.log_on_drop(false);
        Some(Self {
            stream,
            device_name,
            broken,
        })
    }

    fn is_stale(&self) -> bool {
        if self.broken.load(Ordering::Acquire) {
            return true;
        }
        let current_name = cpal::default_host()
            .default_output_device()
            .and_then(|device| device.name().ok());
        current_name != self.device_name
    }
}

struct ActivePlayback {
    tracks: Vec<Option<PathBuf>>,
    muted: Vec<bool>,
    start_time: f64,
    started_at: Instant,
    rate: f32,
}

impl ActivePlayback {
    fn elapsed_position(&self) -> f64 {
        self.start_time + self.started_at.elapsed().as_secs_f64() * f64::from(self.rate)
    }
}

struct AudioEngine {
    output: Option<ActiveOutput>,
    sinks: Vec<Option<Sink>>,
    base_volume: f32,
    active: Option<ActivePlayback>,
    ticks: [SamplesBuffer; 2],
    percussion: [SamplesBuffer; 4],
    last_activity: Instant,
}

impl AudioEngine {
    fn new() -> Self {
        Self {
            output: None,
            sinks: Vec::new(),
            base_volume: 1.0,
            active: None,
            ticks: [tick(590.0), tick(840.0)],
            percussion: [
                BeatSound::HiHat,
                BeatSound::Kick,
                BeatSound::Shaker,
                BeatSound::Cymbal,
            ]
            .map(|sound| sound.percussion_sample().unwrap()),
            last_activity: Instant::now(),
        }
    }

    fn ensure_output(&mut self, check_device: bool) -> bool {
        let needs_reopen = match &self.output {
            None => true,
            Some(output) if check_device => output.is_stale(),
            Some(output) => output.broken.load(Ordering::Acquire),
        };
        if needs_reopen {
            self.sinks.clear();
            self.output = ActiveOutput::open();
        }
        self.output.is_some()
    }

    fn start_sinks(&mut self, tracks: &[Option<PathBuf>], muted: &[bool], time: f64, rate: f32) {
        self.sinks.clear();
        let Some(output) = &self.output else {
            return;
        };
        self.base_volume = 1.0 / tracks.len().max(1) as f32;
        for (index, entry) in tracks.iter().enumerate() {
            let Some(path) = entry else {
                self.sinks.push(None);
                continue;
            };
            let Ok(file) = File::open(path) else {
                self.sinks.push(None);
                continue;
            };
            let Ok(mut source) = Decoder::try_from(file) else {
                self.sinks.push(None);
                continue;
            };
            if time > 0.0 && source.try_seek(Duration::from_secs_f64(time)).is_err() {
                self.sinks.push(None);
                continue;
            }
            let sink = Sink::connect_new(output.stream.mixer());
            sink.set_speed(rate);
            let is_muted = muted.get(index).copied().unwrap_or(false);
            sink.set_volume(if is_muted { 0.0 } else { self.base_volume });
            sink.append(source);
            self.sinks.push(Some(sink));
        }
    }

    fn handle_play(&mut self, tracks: Vec<Option<(PathBuf, bool)>>, time: f64, rate: f32) {
        self.last_activity = Instant::now();
        let paths: Vec<Option<PathBuf>> = tracks
            .iter()
            .map(|entry| entry.as_ref().map(|(path, _)| path.clone()))
            .collect();
        let muted: Vec<bool> = tracks
            .iter()
            .map(|entry| entry.as_ref().is_some_and(|(_, is_muted)| *is_muted))
            .collect();

        if self.ensure_output(true) {
            self.start_sinks(&paths, &muted, time, rate);
        }
        self.active = Some(ActivePlayback {
            tracks: paths,
            muted,
            start_time: time,
            started_at: Instant::now(),
            rate,
        });
    }

    fn handle_set_muted(&mut self, muted: Vec<bool>) {
        if let Some(active) = &mut self.active {
            active.muted = muted.clone();
        }
        for (index, sink) in self.sinks.iter().enumerate() {
            if let Some(sink) = sink {
                let is_muted = muted.get(index).copied().unwrap_or(false);
                sink.set_volume(if is_muted { 0.0 } else { self.base_volume });
            }
        }
    }

    fn handle_stop(&mut self) {
        self.sinks.clear();
        self.active = None;
        self.last_activity = Instant::now();
    }

    fn handle_tick(&mut self, sound: BeatSound, accent: bool) {
        let sample = match sound {
            BeatSound::Default => &self.ticks[usize::from(accent)],
            BeatSound::Off => return,
            BeatSound::HiHat => &self.percussion[0],
            BeatSound::Kick => &self.percussion[1],
            BeatSound::Shaker => &self.percussion[2],
            BeatSound::Cymbal => &self.percussion[3],
        }
        .clone();
        self.last_activity = Instant::now();
        if self.ensure_output(false)
            && let Some(output) = &self.output
        {
            output.stream.mixer().add(sample);
        }
    }

    fn maintain(&mut self) {
        if self.active.is_some() {
            let all_finished =
                !self.sinks.is_empty() && self.sinks.iter().flatten().all(Sink::empty);
            if all_finished {
                self.sinks.clear();
                self.active = None;
                self.last_activity = Instant::now();
                return;
            }
            if self.output.as_ref().is_none_or(ActiveOutput::is_stale) {
                self.sinks.clear();
                self.output = ActiveOutput::open();
                if self.output.is_some()
                    && let Some(active) = &self.active
                {
                    let resume_time = active.elapsed_position();
                    let tracks = active.tracks.clone();
                    let muted = active.muted.clone();
                    let rate = active.rate;
                    self.start_sinks(&tracks, &muted, resume_time, rate);
                    if let Some(active) = &mut self.active {
                        active.start_time = resume_time;
                        active.started_at = Instant::now();
                    }
                }
            }
            return;
        }

        if self.output.is_some() && self.last_activity.elapsed() >= IDLE_RELEASE_TIMEOUT {
            self.sinks.clear();
            self.output = None;
        }
    }
}

pub struct Playback(Option<mpsc::Sender<Command>>);

impl Playback {
    pub fn new() -> Self {
        let (send, receive) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("chart-audio".into())
            .spawn(move || {
                let mut engine = AudioEngine::new();
                loop {
                    let first = if engine.output.is_some() || engine.active.is_some() {
                        match receive.recv_timeout(HEALTH_CHECK_INTERVAL) {
                            Ok(command) => Some(command),
                            Err(RecvTimeoutError::Timeout) => {
                                engine.maintain();
                                continue;
                            }
                            Err(RecvTimeoutError::Disconnected) => break,
                        }
                    } else {
                        match receive.recv() {
                            Ok(command) => Some(command),
                            Err(_) => break,
                        }
                    };

                    // 合并队列中积压的连续播放/停止/静音指令，避免快速拖动时重复解码。
                    let mut pending = Vec::new();
                    if let Some(cmd) = first {
                        pending.push(cmd);
                    }
                    while let Ok(cmd) = receive.try_recv() {
                        pending.push(cmd);
                    }

                    let last_transport = pending
                        .iter()
                        .rposition(|cmd| matches!(cmd, Command::Play { .. } | Command::Stop));
                    for (index, command) in pending.into_iter().enumerate() {
                        match command {
                            Command::Play { tracks, time, rate } => {
                                if Some(index) == last_transport {
                                    engine.handle_play(tracks, time, rate);
                                }
                            }
                            Command::Stop => {
                                if Some(index) == last_transport {
                                    engine.handle_stop();
                                }
                            }
                            Command::SetMuted(muted) => {
                                if last_transport.is_none_or(|pos| index > pos) {
                                    engine.handle_set_muted(muted);
                                }
                            }
                            Command::Tick(sound, accent) => engine.handle_tick(sound, accent),
                        }
                    }
                }
            });
        Self(thread.ok().map(|_| send))
    }

    pub fn play(&self, tracks: &[Track], muted: &[bool], time: f64, rate: f32) {
        let entries = tracks
            .iter()
            .enumerate()
            .map(|(index, track)| {
                (time < track.duration).then(|| {
                    (
                        track.path.clone(),
                        muted.get(index).copied().unwrap_or(false),
                    )
                })
            })
            .collect();
        self.send(Command::Play {
            tracks: entries,
            time,
            rate,
        });
    }

    pub fn set_muted(&self, muted: &[bool]) {
        self.send(Command::SetMuted(muted.to_vec()));
    }

    pub fn stop(&self) {
        self.send(Command::Stop);
    }

    pub fn hit(&self, sound: BeatSound, accent: bool) {
        if sound != BeatSound::Off {
            self.send(Command::Tick(sound, accent));
        }
    }

    fn send(&self, command: Command) {
        if let Some(send) = &self.0 {
            let _ = send.send(command);
        }
    }
}

fn kick_sample() -> SamplesBuffer {
    // 工程作者提供的《阿丘现场鼓声循环1_looperman.wav》。
    // 保留原有立体声，降低音量并对最后 20 ms 做淡出。
    let source = Decoder::try_from(Cursor::new(include_bytes!("../assets/kick.wav").as_slice()))
        .expect("内置底鼓采样须为有效 WAV");
    let channels = source.channels();
    let sample_rate = source.sample_rate();
    SamplesBuffer::new(channels, sample_rate, source.collect::<Vec<_>>())
}

fn percussion(sound: BeatSound) -> SamplesBuffer {
    const SAMPLE_RATE: u32 = 44_100;
    let (duration_ms, attack, decay, gain) = match sound {
        BeatSound::HiHat => (70, 0.0015, 67.0, 0.13),
        BeatSound::Shaker => (110, 0.009, 42.0, 0.16),
        BeatSound::Cymbal => (360, 0.0015, 16.0, 0.12),
        _ => unreachable!("only percussion sounds have synthesized samples"),
    };
    let mut noise_state = 0x6451_7703_u32;
    let mut previous_noise = 0.0;
    let samples: Vec<_> = (0..SAMPLE_RATE * duration_ms / 1000)
        .map(|sample| {
            let time = sample as f32 / SAMPLE_RATE as f32;
            noise_state = noise_state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = ((noise_state >> 8) as f32 / 8_388_608.0) - 1.0;
            let high_noise = (noise - previous_noise) * 0.5;
            previous_noise = noise;
            let wave = match sound {
                BeatSound::HiHat => high_noise,
                BeatSound::Shaker => {
                    let grains = 0.55 + 0.45 * (std::f32::consts::TAU * 78.0 * time).sin();
                    (noise * 0.25 + high_noise * 0.75) * grains
                }
                BeatSound::Cymbal => {
                    let ring = (std::f32::consts::TAU * 3487.0 * time).sin()
                        * (std::f32::consts::TAU * 5179.0 * time).sin();
                    high_noise * 0.8 + ring * 0.2
                }
                _ => unreachable!(),
            };
            gain * (time / attack).min(1.0) * (-decay * time).exp() * wave
        })
        .collect();
    SamplesBuffer::new(1, SAMPLE_RATE, samples)
}

fn tick(frequency: f32) -> SamplesBuffer {
    const SAMPLE_RATE: u32 = 44_100;
    let mut phase = 0.0_f32;
    let samples: Vec<_> = (0..SAMPLE_RATE * 55 / 1000)
        .map(|sample| {
            let time = sample as f32 / SAMPLE_RATE as f32;
            let hz = frequency * (140.0 / frequency).powf((time / 0.045).min(1.0));
            phase = (phase + hz / SAMPLE_RATE as f32).fract();
            let triangle = 1.0 - 4.0 * (phase - 0.5).abs();
            let envelope = 0.14 * (0.001_f32 / 0.14).powf(time / 0.05);
            triangle * envelope
        })
        .collect();
    SamplesBuffer::new(1, SAMPLE_RATE, samples)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_kick_is_a_short_audible_sample() {
        let sample = kick_sample();
        assert_eq!(sample.channels(), 2);
        assert_eq!(sample.sample_rate(), 44_100);
        let duration = sample.total_duration().unwrap();
        assert!((Duration::from_millis(240)..Duration::from_millis(250)).contains(&duration));
        let peak = sample.map(f32::abs).fold(0.0, f32::max);
        assert!((0.15..0.3).contains(&peak));
    }
}
