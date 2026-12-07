use std::{
    env,
    fmt::Write as _,
    fs::{self, File},
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
};

use serde::Deserialize;
use sha2::{Digest, Sha256};

use crate::audio::{PEAKS_PER_SECOND, Track};

const STEM_SCRIPT: &str = "editor/extract_stem_waveforms.py";
const PROGRESS_PREFIX: &str = "ADRB_PROGRESS ";

#[derive(Clone, Debug, PartialEq)]
pub struct StemProgress {
    pub ratio: f32,
    pub stage: String,
}

#[derive(Deserialize)]
struct WaveformPayload {
    duration: f64,
    fps: usize,
    stems: Vec<StemEntry>,
}

#[derive(Deserialize)]
struct StemEntry {
    id: String,
    audio_path: String,
    peaks: Vec<f32>,
}

pub fn load_cached(audio: &Path) -> Option<Vec<Track>> {
    if !audio.is_file() {
        return None;
    }
    let json_path = resolve_output_dir(audio).join("waveforms.json");
    if !json_path.is_file() {
        return None;
    }
    read_waveforms(&json_path).ok()
}

pub fn separate(
    audio: &Path,
    mut on_progress: impl FnMut(StemProgress),
) -> Result<Vec<Track>, String> {
    if !audio.is_file() {
        return Err(format!("未找到音频文件：{}", audio.display()));
    }
    if let Some(tracks) = load_cached(audio) {
        on_progress(StemProgress {
            ratio: 1.0,
            stage: "已加载分轨缓存".into(),
        });
        return Ok(tracks);
    }
    let (script, python) = resolve_runtime()?;
    let output_dir = resolve_output_dir(audio);
    let json_path = output_dir.join("waveforms.json");

    on_progress(StemProgress {
        ratio: 0.01,
        stage: "正在启动分轨进程".into(),
    });

    let mut command = Command::new(&python);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        use windows::Win32::System::Threading::CREATE_NO_WINDOW;
        command.creation_flags(CREATE_NO_WINDOW.0);
    }
    command
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUNBUFFERED", "1")
        .arg("-B")
        .arg("-u")
        .arg(&script)
        .arg(audio)
        .arg("-o")
        .arg(&output_dir)
        .arg("--json-out")
        .arg(&json_path)
        .arg("--fps")
        .arg(PEAKS_PER_SECOND.to_string())
        .arg("--python")
        .arg(&python)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = command
        .spawn()
        .map_err(|error| format!("启动 Demucs 分轨进程失败 · {error}"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "无法读取分轨进程输出".to_owned())?;
    let stderr = child.stderr.take();
    let stderr_handle = thread::spawn(move || {
        let mut text = String::new();
        if let Some(mut pipe) = stderr {
            let _ = pipe.read_to_string(&mut text);
        }
        text
    });

    let mut stdout_tail = String::new();
    let mut reader = BufReader::new(stdout);
    let mut line = String::new();
    while reader.read_line(&mut line).unwrap_or(0) > 0 {
        if let Some(progress) = parse_progress_line(&line) {
            on_progress(progress);
        } else {
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                stdout_tail.clear();
                stdout_tail.push_str(trimmed);
            }
        }
        line.clear();
    }

    let status = child
        .wait()
        .map_err(|error| format!("等待分轨进程失败 · {error}"))?;
    let stderr_text = stderr_handle.join().unwrap_or_default();
    if !status.success() {
        let detail = extract_error_line(&stderr_text)
            .or_else(|| (!stdout_tail.is_empty()).then_some(stdout_tail))
            .unwrap_or_else(|| format!("退出码 {status}"));
        return Err(detail);
    }

    let tracks = read_waveforms(&json_path)?;
    on_progress(StemProgress {
        ratio: 1.0,
        stage: "音轨加载完成".into(),
    });
    Ok(tracks)
}

fn parse_progress_line(line: &str) -> Option<StemProgress> {
    let rest = line.trim().strip_prefix(PROGRESS_PREFIX)?;
    let (percent, stage) = rest.split_once(' ')?;
    let percent: u8 = percent.parse().ok()?;
    let stage = stage.trim();
    if stage.is_empty() {
        return None;
    }
    Some(StemProgress {
        ratio: (f32::from(percent.min(100)) / 100.0).clamp(0.0, 1.0),
        stage: stage.to_owned(),
    })
}

fn read_waveforms(json_path: &Path) -> Result<Vec<Track>, String> {
    let raw = fs::read(json_path)
        .map_err(|error| format!("读取分轨波形数据失败（{}）· {error}", json_path.display()))?;
    let payload: WaveformPayload =
        serde_json::from_slice(&raw).map_err(|error| format!("解析分轨波形数据失败 · {error}"))?;
    if payload.stems.is_empty() {
        return Err("分轨脚本未输出任何音轨".into());
    }

    let mut tracks = Vec::with_capacity(payload.stems.len());
    for stem in payload.stems {
        let path = PathBuf::from(&stem.audio_path);
        if !path.is_file() {
            return Err(format!("未找到分轨音频文件：{}", path.display()));
        }
        let name = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .filter(|stem| !stem.is_empty())
            .unwrap_or(&stem.id)
            .to_owned();
        let track = if payload.fps == PEAKS_PER_SECOND && !stem.peaks.is_empty() {
            let duration = if payload.duration > 0.0 {
                payload.duration
            } else {
                stem.peaks.len() as f64 / PEAKS_PER_SECOND as f64
            };
            Track::from_peaks(path, name, duration, stem.peaks)
        } else {
            Track::read(path)?
        };
        tracks.push(track);
    }
    Ok(tracks)
}

fn resolve_runtime() -> Result<(PathBuf, PathBuf), String> {
    let executable = env::current_exe().map_err(|error| error.to_string())?;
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
    let script = root.join(STEM_SCRIPT);
    if !script.is_file() {
        return Err(format!("未找到分轨脚本：{}", script.display()));
    }
    if !python.is_file() {
        return Err(format!("未找到虚拟环境 Python：{}", python.display()));
    }
    Ok((script, python))
}

fn resolve_output_dir(audio: &Path) -> PathBuf {
    let stem = audio
        .file_stem()
        .and_then(|stem| stem.to_str())
        .filter(|stem| !stem.is_empty())
        .unwrap_or("audio");
    let key = match audio_digest(audio) {
        Ok(digest) => format!("{stem}-{digest}"),
        Err(_) => stem.to_owned(),
    };
    if let Ok(executable) = env::current_exe()
        && let Some(directory) = executable.parent()
    {
        return directory.join("cache/stems").join(key);
    }
    env::temp_dir().join("adrb-stems").join(key)
}

fn audio_digest(audio: &Path) -> Result<String, std::io::Error> {
    let mut file = File::open(audio)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(12);
    for byte in &digest[..6] {
        let _ = write!(&mut hex, "{byte:02x}");
    }
    Ok(hex)
}

fn extract_error_line(output: &str) -> Option<String> {
    output
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use std::{env, fs};

    use serde_json::json;
    use tempfile::tempdir;

    use crate::audio::PEAKS_PER_SECOND;

    use super::{StemProgress, load_cached, parse_progress_line, resolve_output_dir};

    #[test]
    fn parses_structured_progress_lines() {
        assert_eq!(
            parse_progress_line("ADRB_PROGRESS 42 正在分离音轨\n"),
            Some(StemProgress {
                ratio: 0.42,
                stage: "正在分离音轨".into(),
            })
        );
        assert_eq!(
            parse_progress_line("ADRB_PROGRESS 120 正在提取波形 (6/6)\r\n"),
            Some(StemProgress {
                ratio: 1.0,
                stage: "正在提取波形 (6/6)".into(),
            })
        );
        assert_eq!(parse_progress_line("普通日志输出"), None);
    }

    #[test]
    fn cache_dir_lives_under_executable_cache_and_distinguishes_content() {
        let dir = tempdir().unwrap();
        let a = dir.path().join("song.ogg");
        let b = dir.path().join("sub/song.ogg");
        fs::create_dir_all(b.parent().unwrap()).unwrap();
        fs::write(&a, b"audio-content-a").unwrap();
        fs::write(&b, b"audio-content-b").unwrap();

        let out_a = resolve_output_dir(&a);
        let out_b = resolve_output_dir(&b);
        let exe_cache = env::current_exe()
            .unwrap()
            .parent()
            .unwrap()
            .join("cache/stems");
        assert!(out_a.starts_with(&exe_cache));
        assert!(out_b.starts_with(&exe_cache));
        assert_ne!(out_a, out_b);
    }

    #[test]
    fn load_cached_reads_existing_stems_and_skips_missing_files() {
        let dir = tempdir().unwrap();
        let audio = dir.path().join("demo.ogg");
        fs::write(&audio, b"unique-audio-for-cache-test").unwrap();

        let output_dir = resolve_output_dir(&audio);
        let _ = fs::remove_dir_all(&output_dir);
        fs::create_dir_all(&output_dir).unwrap();

        let stem_wav = output_dir.join("drums.wav");
        fs::write(&stem_wav, b"stub").unwrap();
        let json_path = output_dir.join("waveforms.json");
        let payload = json!({
            "duration": 1.0,
            "fps": PEAKS_PER_SECOND,
            "stems": [{
                "id": "drums",
                "audio_path": stem_wav.to_string_lossy(),
                "peaks": [0.2, 0.8]
            }]
        });
        fs::write(&json_path, serde_json::to_vec(&payload).unwrap()).unwrap();

        let tracks = load_cached(&audio).expect("expected cached stems");
        assert_eq!(tracks.len(), 1);
        assert_eq!(tracks[0].name, "drums");
        assert_eq!(tracks[0].path, stem_wav);

        fs::remove_file(&stem_wav).unwrap();
        assert!(load_cached(&audio).is_none());

        let _ = fs::remove_dir_all(&output_dir);
    }
}
