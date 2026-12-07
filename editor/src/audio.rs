use std::{fs::File, path::PathBuf, sync::mpsc, thread, time::Duration};

use rodio::{Decoder, OutputStreamBuilder, Sink, Source, buffer::SamplesBuffer};

pub const PEAKS_PER_SECOND: usize = 100;
pub const MAX_TRACKS: usize = 6;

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
        files: Vec<PathBuf>,
        time: f64,
        rate: f32,
    },
    Stop,
    Tick(bool),
}

pub struct Playback(Option<mpsc::Sender<Command>>);

impl Playback {
    pub fn new() -> Self {
        let (send, receive) = mpsc::channel();
        let thread = thread::Builder::new()
            .name("chart-audio".into())
            .spawn(move || {
                let Ok(mut output) = OutputStreamBuilder::open_default_stream() else {
                    return;
                };
                output.log_on_drop(false);
                let ticks = [tick(590.0), tick(840.0)];
                let mut sinks = Vec::new();
                while let Ok(command) = receive.recv() {
                    match command {
                        Command::Play { files, time, rate } => {
                            sinks.clear();
                            let volume = 1.0 / files.len().max(1) as f32;
                            for file in files {
                                let Ok(file) = File::open(file) else { continue };
                                let Ok(mut source) = Decoder::try_from(file) else {
                                    continue;
                                };
                                if time > 0.0
                                    && source.try_seek(Duration::from_secs_f64(time)).is_err()
                                {
                                    continue;
                                }
                                let sink = Sink::connect_new(output.mixer());
                                sink.set_speed(rate);
                                sink.set_volume(volume);
                                sink.append(source);
                                sinks.push(sink);
                            }
                        }
                        Command::Stop => sinks.clear(),
                        Command::Tick(accent) => {
                            output.mixer().add(ticks[usize::from(accent)].clone())
                        }
                    }
                }
            });
        Self(thread.ok().map(|_| send))
    }

    pub fn play(&self, tracks: &[Track], time: f64, rate: f32) {
        let files = tracks
            .iter()
            .filter(|track| time < track.duration)
            .map(|track| track.path.clone())
            .collect();
        self.send(Command::Play { files, time, rate });
    }

    pub fn stop(&self) {
        self.send(Command::Stop);
    }

    pub fn hit(&self, accent: bool) {
        self.send(Command::Tick(accent));
    }

    fn send(&self, command: Command) {
        if let Some(send) = &self.0 {
            let _ = send.send(command);
        }
    }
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
