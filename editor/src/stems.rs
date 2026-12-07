use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use serde::Deserialize;

use crate::audio::{PEAKS_PER_SECOND, Track};

const SKILL_SCRIPT: &str = ".agents/skills/adrb-chart-design/scripts/extract_stem_waveforms.py";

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

pub fn separate(audio: &Path) -> Result<Vec<Track>, String> {
    if !audio.is_file() {
        return Err(format!("未找到音频文件：{}", audio.display()));
    }
    let repo_root = find_repo_root();
    let script = find_script(repo_root.as_deref())?;
    let python = venv_python()?;
    let output_dir = resolve_output_dir(audio, repo_root.as_deref());
    let json_path = output_dir.join("waveforms.json");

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
        .arg("-B")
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

    let output = command
        .output()
        .map_err(|error| format!("启动 Demucs 分轨进程失败 · {error}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let detail = extract_error_line(&stderr)
            .or_else(|| extract_error_line(&stdout))
            .unwrap_or_else(|| format!("退出码 {}", output.status));
        return Err(detail);
    }

    let raw = fs::read(&json_path)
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

fn find_repo_root() -> Option<PathBuf> {
    let mut seeds = Vec::new();
    if let Ok(executable) = env::current_exe()
        && let Some(parent) = executable.parent()
    {
        seeds.push(parent.to_path_buf());
    }
    if let Ok(cwd) = env::current_dir() {
        seeds.push(cwd);
    }
    seeds.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".."));

    for seed in seeds {
        for ancestor in seed.ancestors() {
            if ancestor.join(SKILL_SCRIPT).is_file() {
                return Some(ancestor.to_path_buf());
            }
        }
    }
    None
}

fn find_script(repo_root: Option<&Path>) -> Result<PathBuf, String> {
    if let Ok(executable) = env::current_exe()
        && let Some(directory) = executable.parent()
    {
        let bundled = directory.join("resources/scripts/extract_stem_waveforms.py");
        if bundled.is_file() {
            return Ok(bundled);
        }
    }
    if let Some(root) = repo_root {
        let script = root.join(SKILL_SCRIPT);
        if script.is_file() {
            return Ok(script);
        }
    }
    Err("未找到 extract_stem_waveforms.py 分轨脚本".into())
}

fn venv_python() -> Result<PathBuf, String> {
    let executable = env::current_exe().map_err(|error| error.to_string())?;
    let directory = executable.parent().ok_or("无法确定编辑器路径")?;
    let bundled = directory.join("resources");
    let python = if bundled.join("editor/preview.py").is_file() {
        if cfg!(target_os = "windows") {
            bundled.join("python/python.exe")
        } else {
            bundled.join("python/bin/python")
        }
    } else {
        let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
        if cfg!(target_os = "windows") {
            repo.join(".venv/Scripts/python.exe")
        } else {
            repo.join(".venv/bin/python")
        }
    };
    if !python.is_file() {
        return Err(format!("未找到虚拟环境 Python：{}", python.display()));
    }
    Ok(python)
}

fn resolve_output_dir(audio: &Path, repo_root: Option<&Path>) -> PathBuf {
    let stem = audio
        .file_stem()
        .and_then(|stem| stem.to_str())
        .filter(|stem| !stem.is_empty())
        .unwrap_or("audio");
    if let Some(root) = repo_root {
        return root.join(".tmp").join(format!("{stem}_stems"));
    }
    if let Ok(executable) = env::current_exe()
        && let Some(directory) = executable.parent()
    {
        return directory.join("cache/stems").join(stem);
    }
    env::temp_dir().join("adrb-stems").join(stem)
}

fn extract_error_line(output: &str) -> Option<String> {
    output
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(str::to_owned)
}
