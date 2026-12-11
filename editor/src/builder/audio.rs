use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{BufReader, BufWriter, Cursor},
    num::{NonZeroU8, NonZeroU32},
    path::{Path, PathBuf},
};

use rodio::{Decoder, Source};
use serde_json::{Map, Value, json};
use vorbis_enc::{BitrateManagementStrategy, EncoderBuilder};

use crate::audio::BeatSound;

use super::model::{CHART_SOUND_PREFIX, Chart, py_round};

pub const SOUND_DIR_REL: &str = "sounds/adrb";
pub const DEFINITIONS_REL: &str = "sounds/sound_definitions.json";
pub const COUNT_AUDIO_REL: &str = "assets/sounds/count.ogg";
pub const SAMPLE_RATE: u32 = 48_000;
pub const BITRATE_BPS: u32 = 96_000;
pub const DEFAULT_SCREEN_RANGE: f64 = 16.0;

#[derive(Clone)]
pub struct PcmAudio {
    pub sample_rate: u32,
    pub channels: u16,
    pub frames: u64,
    /// Interleaved f32 samples in [-1.0, 1.0].
    pub samples: Vec<f32>,
}

pub fn decode_audio_file(path: &Path) -> Result<PcmAudio, String> {
    let file =
        File::open(path).map_err(|e| format!("打开音频文件失败（{}）：{e}", path.display()))?;
    let decoder = Decoder::try_from(BufReader::new(file))
        .map_err(|e| format!("解码音频失败（{}）：{e}", path.display()))?;
    collect_pcm(decoder, &path.display().to_string())
}

pub fn decode_audio_bytes(bytes: &[u8], label: &str) -> Result<PcmAudio, String> {
    let cursor = Cursor::new(bytes.to_vec());
    let decoder = Decoder::try_from(cursor).map_err(|e| format!("解码音频失败（{label}）：{e}"))?;
    collect_pcm(decoder, label)
}

fn collect_pcm(source: impl Source, label: &str) -> Result<PcmAudio, String> {
    let channels = source.channels();
    let sample_rate = source.sample_rate();
    if channels == 0 || sample_rate == 0 {
        return Err(format!("音频参数无效（{label}）：{channels}ch @ {sample_rate}Hz"));
    }
    let samples: Vec<f32> = source.collect();
    let frames = (samples.len() / usize::from(channels)) as u64;
    if frames == 0 {
        return Err(format!("音频文件没有有效采样（{label}）"));
    }
    Ok(PcmAudio {
        sample_rate,
        channels,
        frames,
        samples,
    })
}

/// 16-tap 窗控 Sinc 重采样，将任意采样率高质量转换至目标采样率。
pub fn resample_pcm(audio: &PcmAudio, target_rate: u32) -> PcmAudio {
    if audio.sample_rate == target_rate {
        return audio.clone();
    }
    let ch = usize::from(audio.channels);
    let src_frames = audio.frames as usize;
    let ratio = f64::from(target_rate) / f64::from(audio.sample_rate);
    let dst_frames = ((src_frames as f64) * ratio).round().max(1.0) as usize;
    let cutoff = if target_rate < audio.sample_rate {
        ratio
    } else {
        1.0
    };
    const TAPS: isize = 16;

    let mut out = vec![0.0_f32; dst_frames * ch];
    for dst_i in 0..dst_frames {
        let src_pos = (dst_i as f64) / ratio;
        let center = src_pos.floor() as isize;
        for c in 0..ch {
            let mut sum = 0.0_f64;
            let mut norm = 0.0_f64;
            for k in -TAPS + 1..=TAPS {
                let idx = center + k;
                if idx < 0 || idx >= src_frames as isize {
                    continue;
                }
                let x = src_pos - (idx as f64);
                let sinc = if x.abs() < 1e-8 {
                    cutoff
                } else {
                    let arg = std::f64::consts::PI * x * cutoff;
                    arg.sin() / (std::f64::consts::PI * x)
                };
                let win_pos = 0.5 + 0.5 * x / (TAPS as f64);
                let window = 0.5 - 0.5 * (std::f64::consts::TAU * win_pos).cos();
                let w = sinc * window;
                sum += f64::from(audio.samples[idx as usize * ch + c]) * w;
                norm += w;
            }
            let sample = if norm.abs() > 1e-9 { sum / norm } else { sum };
            out[dst_i * ch + c] = sample.clamp(-1.0, 1.0) as f32;
        }
    }

    PcmAudio {
        sample_rate: target_rate,
        channels: audio.channels,
        frames: dst_frames as u64,
        samples: out,
    }
}

pub fn adapt_channels(audio: &PcmAudio, target_channels: u16) -> PcmAudio {
    if audio.channels == target_channels {
        return audio.clone();
    }
    let src_ch = usize::from(audio.channels);
    let dst_ch = usize::from(target_channels);
    let frames = audio.frames as usize;
    let mut out = vec![0.0_f32; frames * dst_ch];

    for f in 0..frames {
        let src_base = f * src_ch;
        let dst_base = f * dst_ch;
        if src_ch == 1 {
            let s = audio.samples[src_base];
            for c in 0..dst_ch {
                out[dst_base + c] = s;
            }
        } else if dst_ch == 1 {
            let sum: f32 = audio.samples[src_base..src_base + src_ch].iter().sum();
            out[dst_base] = sum / (src_ch as f32);
        } else {
            for c in 0..dst_ch {
                out[dst_base + c] = audio.samples[src_base + (c % src_ch)];
            }
        }
    }

    PcmAudio {
        sample_rate: audio.sample_rate,
        channels: target_channels,
        frames: audio.frames,
        samples: out,
    }
}

fn encode_vorbis_ogg(
    path: &Path,
    sample_rate: u32,
    channels: u16,
    planar: &[Vec<f32>],
    strategy: BitrateManagementStrategy,
) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建音频输出目录失败：{e}"))?;
    }
    let rate = NonZeroU32::new(sample_rate).ok_or("音频采样率不能为 0")?;
    let ch = NonZeroU8::new(u8::try_from(channels).map_err(|_| "音频声道数过多")?)
        .ok_or("音频声道数不能为 0")?;
    let file = File::create(path).map_err(|e| format!("创建 OGG 文件失败（{}）：{e}", path.display()))?;
    let writer = BufWriter::new(file);

    let mut encoder = EncoderBuilder::new(rate, ch, writer)
        .bitrate_management_strategy(strategy)
        .build()
        .map_err(|e| format!("初始化 Vorbis 编码器失败：{e}"))?;

    let total_frames = planar.first().map_or(0, Vec::len);
    const CHUNK: usize = 4096;
    let mut offset = 0usize;
    let mut refs: Vec<&[f32]> = Vec::with_capacity(planar.len());
    while offset < total_frames {
        let end = (offset + CHUNK).min(total_frames);
        refs.clear();
        for ch_buf in planar {
            refs.push(&ch_buf[offset..end]);
        }
        encoder
            .encode_audio_block(&refs)
            .map_err(|e| format!("Vorbis 编码块失败：{e}"))?;
        offset = end;
    }
    encoder
        .finish()
        .map_err(|e| format!("完成 Vorbis 流写入失败：{e}"))?;
    Ok(())
}

/// 将任意支持格式的音频（bytes 或文件路径）落盘为 `.ogg` 并返回 `(frames, sample_rate)`。
pub fn write_source_ogg(
    embedded_bytes: &[u8],
    format_ext: &str,
    target_ogg: &Path,
) -> Result<(u64, u32), String> {
    let pcm = decode_audio_bytes(embedded_bytes, "embedded_audio")?;
    if let Some(parent) = target_ogg.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建音源目录失败：{e}"))?;
    }
    if format_ext.eq_ignore_ascii_case("ogg") {
        fs::write(target_ogg, embedded_bytes)
            .map_err(|e| format!("写入原曲 OGG 失败（{}）：{e}", target_ogg.display()))?;
        return Ok((pcm.frames, pcm.sample_rate));
    }

    let ch = usize::from(pcm.channels);
    let frames = pcm.frames as usize;
    let mut planar = vec![vec![0.0_f32; frames]; ch];
    for f in 0..frames {
        for c in 0..ch {
            planar[c][f] = pcm.samples[f * ch + c];
        }
    }
    encode_vorbis_ogg(
        target_ogg,
        pcm.sample_rate,
        pcm.channels,
        &planar,
        BitrateManagementStrategy::QualityVbr {
            target_quality: 0.6,
        },
    )?;
    Ok((pcm.frames, pcm.sample_rate))
}

/// 生成某首谱面在 `sound_definitions.json` 中的全部入口定义与相对路径。
pub fn audio_definitions(
    chart: &Chart,
    screen_range: f64,
) -> Result<(BTreeMap<String, Value>, Vec<PathBuf>), String> {
    let directory = PathBuf::from(SOUND_DIR_REL).join(&chart.id);
    let sounds: BTreeMap<usize, &str> = chart
        .music
        .iter()
        .map(|(step, _, s)| (*step, s.as_str()))
        .collect();
    let mut definitions = BTreeMap::new();
    let mut outputs = Vec::new();

    let mut steps: Vec<usize> = chart
        .checkpoints
        .iter()
        .copied()
        .chain(std::iter::once(chart.first_step))
        .collect();
    steps.sort_unstable();
    steps.dedup();

    for step in steps {
        let sound = format!("{CHART_SOUND_PREFIX}{}.{step}", chart.id);
        let actual = sounds.get(&step).copied().unwrap_or("");
        if actual != sound {
            return Err(format!("{}: expected sound {sound}, got {actual}", chart.path));
        }
        let path = directory.join(format!("{step}.ogg"));
        let sound_name = format!("{SOUND_DIR_REL}/{}/{step}", chart.id);
        definitions.insert(
            sound,
            json!({
                "category": "record",
                "min_distance": 1,
                "max_distance": screen_range as i64,
                "sounds": [{
                    "name": sound_name,
                    "stream": false,
                }]
            }),
        );
        outputs.push(path);
    }

    Ok((definitions, outputs))
}

fn mix_at(planar: &mut [Vec<f32>], clip: &PcmAudio, start: i64, max_frames: usize) {
    let src_start = start.saturating_neg().max(0) as usize;
    let dst_start = start.max(0) as usize;
    let frames = (clip.frames as usize)
        .min(max_frames)
        .saturating_sub(src_start)
        .min(planar[0].len().saturating_sub(dst_start));
    for frame in 0..frames {
        let src = (src_start + frame) * usize::from(clip.channels);
        for (channel, samples) in planar.iter_mut().enumerate() {
            samples[dst_start + frame] += clip.samples[src + channel];
        }
    }
}

/// 为开局和每个检查点生成混入提示音的 96 kbps OGG 音轨。
pub fn build_resume_audio_for_chart(
    source_audio: &Path,
    count_audio: &Path,
    chart: &Chart,
    destination: &Path,
    beat_sound: Option<BeatSound>,
    mut on_clip: impl FnMut(usize, usize, usize),
) -> Result<usize, String> {
    struct Entry {
        start_sample: i64,
        entry_sample: i64,
        origin_sample: i64,
        cues: Vec<i64>,
    }

    let music_times: BTreeMap<usize, f64> =
        chart.music.iter().map(|&(step, at, _)| (step, at)).collect();
    let mut steps: Vec<usize> = chart
        .checkpoints
        .iter()
        .copied()
        .chain(std::iter::once(chart.first_step))
        .collect();
    steps.sort_unstable();
    steps.dedup();

    let mut entries: BTreeMap<usize, Entry> = BTreeMap::new();
    for step in steps {
        let origin_sample = py_round(chart.song_origin(step) * f64::from(SAMPLE_RATE));
        let music_time = music_times[&step];
        let start_sample =
            py_round(chart.resume_music_start(step, music_time) * f64::from(SAMPLE_RATE));
        let entry_sample = py_round(music_time * f64::from(SAMPLE_RATE));
        let mut cue_samples: Vec<i64> = chart
            .count_in_cues(step)
            .into_iter()
            .map(|at| py_round(at * f64::from(SAMPLE_RATE)) - origin_sample)
            .collect();
        cue_samples.sort_unstable();
        cue_samples.dedup();
        entries.insert(
            step,
            Entry {
                start_sample,
                entry_sample,
                origin_sample,
                cues: cue_samples,
            },
        );
    }

    let raw_music = decode_audio_file(source_audio)?;
    let music = resample_pcm(&raw_music, SAMPLE_RATE);
    let music_frames = music.frames as i64;
    for (&step, entry) in &entries {
        if entry.entry_sample >= music_frames {
            return Err(format!("第 {step} 砖的原曲入点已超出完整音频长度"));
        }
    }

    let count_clip = if entries.values().any(|e| !e.cues.is_empty()) {
        let raw_count = decode_audio_file(count_audio)?;
        let resampled_count = resample_pcm(&raw_count, SAMPLE_RATE);
        Some(adapt_channels(&resampled_count, music.channels))
    } else {
        None
    };
    let beat_clip = beat_sound
        .and_then(BeatSound::percussion_sample)
        .map(|sample| collect_pcm(sample, "打拍声"))
        .transpose()?
        .map(|pcm| adapt_channels(&resample_pcm(&pcm, SAMPLE_RATE), music.channels));

    let ch = usize::from(music.channels);
    let total = entries.len();
    let strategy = BitrateManagementStrategy::Managed {
        minimum_bitrate: Some(NonZeroU32::new(BITRATE_BPS).unwrap()),
        average_bitrate: Some(NonZeroU32::new(BITRATE_BPS).unwrap()),
        maximum_bitrate: Some(NonZeroU32::new(BITRATE_BPS).unwrap()),
    };

    fs::create_dir_all(destination).map_err(|e| format!("创建音轨输出目录失败：{e}"))?;

    for (idx, (&step, entry)) in entries.iter().enumerate() {
        on_clip(step, idx + 1, total);
        let delay = entry.start_sample - entry.origin_sample;
        let trim_start = entry.start_sample.max(0) as usize;
        let trimmed_len = (music.frames as usize).saturating_sub(trim_start);
        let fade_samples = if entry.start_sample < entry.entry_sample {
            (entry.entry_sample - entry.start_sample) as usize
        } else {
            0
        };

        // 计算输出总帧数：包含延迟后的音乐长度与全部倒数响铃结尾。
        let music_out_len = if delay >= 0 {
            delay as usize + trimmed_len
        } else {
            trimmed_len.saturating_sub((-delay) as usize)
        };
        let count_frames = count_clip.as_ref().map_or(0usize, |c| c.frames as usize);
        let mut countdown_len = 0usize;
        if let Some(last_cue) = entry.cues.last() {
            let end = *last_cue + count_frames as i64;
            if end > 0 {
                countdown_len = end as usize;
            }
        }
        let out_frames = music_out_len.max(countdown_len).max(1);
        let mut planar = vec![vec![0.0_f32; out_frames]; ch];

        // 写入原曲（带可选线性淡入和采样对齐延迟）
        let src_skip = if delay < 0 { (-delay) as usize } else { 0 };
        let dst_offset = if delay > 0 { delay as usize } else { 0 };
        for rel in src_skip..trimmed_len {
            let dst_f = dst_offset + (rel - src_skip);
            if dst_f >= out_frames {
                break;
            }
            let gain = if fade_samples > 0 && rel < fade_samples {
                (rel as f32) / (fade_samples as f32)
            } else {
                1.0
            };
            let src_base = (trim_start + rel) * ch;
            for c in 0..ch {
                planar[c][dst_f] = music.samples[src_base + c] * gain;
            }
        }

        // 写入倒数音效（与 amix=inputs=2:duration=longest:normalize=0 一致，直接相加）
        if let Some(count) = &count_clip
            && !entry.cues.is_empty()
        {
            for i in 0..entry.cues.len() {
                let cue_start = entry.cues[i];
                let cue_end = entry
                    .cues
                    .get(i + 1)
                    .copied()
                    .unwrap_or(cue_start + count_frames as i64);
                let max_frames = (cue_end - cue_start).max(0) as usize;
                mix_at(&mut planar, count, cue_start, max_frames);
            }
        }

        let mut mixed_beat = false;
        if let Some(beat) = &beat_clip {
            // 预览在进入普通砖时发声。续播从当前砖出发，首个打拍对应下一次落砖。
            for arc in &chart.arcs[step + 1..] {
                if arc.auto || arc.start <= 0.0 {
                    continue;
                }
                let start = py_round(arc.start * f64::from(SAMPLE_RATE)) - entry.origin_sample;
                if start >= music_out_len as i64 {
                    break;
                }
                mix_at(
                    &mut planar,
                    beat,
                    start,
                    music_out_len.saturating_sub(start.max(0) as usize),
                );
                mixed_beat = true;
            }
        }

        let peak = if mixed_beat {
            planar
                .iter()
                .flatten()
                .map(|sample| sample.abs())
                .fold(1.0_f32, f32::max)
        } else {
            1.0
        };
        for ch_buf in &mut planar {
            for sample in ch_buf {
                *sample = (*sample / peak).clamp(-1.0, 1.0);
            }
        }

        let target = destination.join(format!("{step}.ogg"));
        encode_vorbis_ogg(&target, SAMPLE_RATE, music.channels, &planar, strategy)?;
    }

    Ok(entries.len())
}

pub fn serialize_sound_definitions(data: &Map<String, Value>) -> Result<String, String> {
    let mut s = serde_json::to_string_pretty(&Value::Object(data.clone()))
        .map_err(|e| format!("序列化 sound_definitions.json 失败：{e}"))?;
    s.push('\n');
    Ok(super::normalize_crlf(&s))
}

#[cfg(test)]
mod tests {
    use std::{fs, path::Path};

    use serde_json::json;
    use tempfile::tempdir;
    use vorbis_enc::BitrateManagementStrategy;

    use super::{
        COUNT_AUDIO_REL, DEFAULT_SCREEN_RANGE, SAMPLE_RATE, audio_definitions,
        build_resume_audio_for_chart, decode_audio_file, encode_vorbis_ogg,
    };
    use crate::{
        audio::BeatSound,
        builder::{
            model::Chart,
            py_literal::{extract_top_level_assignment, py_value_to_json},
        },
    };

    fn repo_root() -> &'static Path {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("editor parent is repo")
    }

    #[test]
    fn encodes_valid_48khz_vorbis_resume_tracks() {
        let root = repo_root();
        let chart_src =
            fs::read_to_string(root.join("src/bp/adrb_scripts/lib/charts/test_chart3.py")).unwrap();
        let val = extract_top_level_assignment(&chart_src, "CHART").unwrap();
        let chart = Chart::compile(
            "adrb_scripts.lib.charts.test_chart3",
            &py_value_to_json(&val),
        )
        .unwrap();

        let (defs, outputs) = audio_definitions(&chart, DEFAULT_SCREEN_RANGE).unwrap();
        assert_eq!(defs.len(), 2);
        assert_eq!(outputs.len(), 2);

        let stage = tempdir().unwrap();
        let count = build_resume_audio_for_chart(
            &root.join("assets/songs/test_chart3.ogg"),
            &root.join(COUNT_AUDIO_REL),
            &chart,
            stage.path(),
            None,
            |_, _, _| {},
        )
        .unwrap();
        assert_eq!(count, 2);

        let ogg_path = stage.path().join("0.ogg");
        assert!(ogg_path.is_file());
        let decoded = decode_audio_file(&ogg_path).unwrap();
        assert_eq!(decoded.sample_rate, SAMPLE_RATE);
        let duration = decoded.frames as f64 / f64::from(decoded.sample_rate);
        assert!(duration > 20.0);
    }

    #[test]
    fn bakes_beats_at_the_landing_times_of_opening_and_checkpoint_tracks() {
        let chart = Chart::compile(
            "adrb_scripts.lib.charts.bake",
            &json!({
                "settings": {"bpm": 120, "song_filename": "bake.ogg", "countdown_ticks": 2},
                "angle_data": [0, 0, 999, 0, 0, 0],
                "actions": [
                    {"floor": 3, "event_type": "Checkpoint"},
                    {"floor": 4, "event_type": "Pause", "duration": 1}
                ]
            }),
        )
        .unwrap();
        let stage = tempdir().unwrap();
        let music = stage.path().join("bake.ogg");
        let countdown = stage.path().join("count.ogg");
        for (path, frames) in [(&music, 4 * SAMPLE_RATE as usize), (&countdown, 2400)] {
            encode_vorbis_ogg(
                path,
                SAMPLE_RATE,
                1,
                &[vec![0.0; frames]],
                BitrateManagementStrategy::QualityVbr {
                    target_quality: 0.6,
                },
            )
            .unwrap();
        }

        let baked = stage.path().join("baked");
        let clean = stage.path().join("clean");
        for (dir, sound) in [(&baked, BeatSound::Kick), (&clean, BeatSound::Off)] {
            assert_eq!(
                build_resume_audio_for_chart(
                    &music,
                    &countdown,
                    &chart,
                    dir,
                    Some(sound),
                    |_, _, _| {}
                )
                .unwrap(),
                2
            );
        }

        for (step, first_landing) in [(0, 3), (3, 4)] {
            let path = format!("{step}.ogg");
            let output = decode_audio_file(&baked.join(&path)).unwrap();
            let reference = decode_audio_file(&clean.join(path)).unwrap();
            assert!(output.frames.abs_diff(reference.frames) <= 2048);
            assert!(reference.samples.iter().all(|sample| sample.abs() < 0.001));
            let first_beat = chart.arcs[first_landing].start - chart.song_origin(step);
            let frame = (first_beat * f64::from(SAMPLE_RATE)).round() as usize;
            assert!(
                output.samples[..frame - 2400]
                    .iter()
                    .all(|sample| sample.abs() < 0.001)
            );
            assert!(
                output.samples[frame..frame + 2400]
                    .iter()
                    .any(|sample| sample.abs() > 0.05)
            );
            let post_pause = chart.arcs[5].start - chart.song_origin(step);
            let frame = (post_pause * f64::from(SAMPLE_RATE)).round() as usize;
            assert!(
                output.samples[frame..frame + 2400]
                    .iter()
                    .any(|sample| sample.abs() > 0.05)
            );
        }
    }
}
